import 'package:flutter/services.dart' show LogicalKeyboardKey, TextInputAction;
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:tianxuan_flutter_ui/tianxuan_flutter_ui.dart';

import 'support/memory_files.dart';

Finder _key(String name) => find.byKey(ValueKey('ide.' + name));
Finder get _input => _key('finder.input');

void main() {
  late MemoryFiles files;
  late WorkspaceController work;

  Future<void> mount(
    WidgetTester tester, {
    double width = 1080,
    List<String> tabs = const [],
  }) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = Size(width, 720);
    files = MemoryFiles();
    work = WorkspaceController(project: 'desk', files: files);
    addTearDown(() {
      work.dispose();
      tester.view.resetDevicePixelRatio();
      tester.view.resetPhysicalSize();
    });
    for (final path in tabs) {
      await work.open(path);
    }
    await tester.pumpWidget(MaterialApp(home: IdeShell(controller: work)));
    await tester.pumpAndSettle();
    await tester.tap(_key('find'));
    await tester.pumpAndSettle();
    expect(tester.widget<TextField>(_input).focusNode!.hasFocus, isTrue);
  }

  void opened(WidgetTester tester, String path, {int reads = 1}) {
    expect(_key('finder'), findsNothing);
    expect(work.current!.path, path);
    expect(work.current!.ready, isTrue);
    expect(files.reads, reads);
    expect(files.writes, 0);
    expect(tester.takeException(), isNull);
  }

  for (final (width, name, key) in [
    (320.0, 'Enter', LogicalKeyboardKey.enter),
    (740.0, 'numpad Enter', LogicalKeyboardKey.numpadEnter),
    (1080.0, 'Go', null),
  ]) {
    testWidgets(
      'fresh $name at $width opens exactly once after ignoring a stale command',
      (tester) async {
        await mount(tester, width: width);
        Future<void> submit() async {
          if (key == null) {
            await tester.testTextInput.receiveAction(TextInputAction.go);
          } else {
            await tester.sendKeyEvent(key);
          }
        }

        await work.browse('src');
        await submit();
        await tester.pumpAndSettle();
        expect(files.reads, 0);
        expect(_key('finder.item.src/main.dart'), findsOneWidget);
        expect(tester.widget<TextField>(_input).focusNode!.hasFocus, isTrue);
        await submit();
        await tester.pumpAndSettle();
        opened(tester, 'src/main.dart');
        expect(work.directory, 'src');
        expect(
          tester.widget<TextField>(_key('text')).focusNode!.hasFocus,
          key != null,
        );
      },
    );
  }

  testWidgets(
    'a deliberate arrow and Enter work together without another frame',
    (tester) async {
      await mount(tester);
      await tester.sendKeyEvent(LogicalKeyboardKey.arrowDown);
      await tester.sendKeyEvent(LogicalKeyboardKey.enter);
      await tester.pumpAndSettle();
      opened(tester, 'a.txt');
    },
  );

  testWidgets(
    'a deliberate filter and Go work together without another frame',
    (tester) async {
      await mount(tester);
      tester.testTextInput.updateEditingValue(
        const TextEditingValue(
          text: 'b.',
          selection: TextSelection.collapsed(offset: 2),
        ),
      );
      await tester.testTextInput.receiveAction(TextInputAction.go);
      await tester.pumpAndSettle();
      opened(tester, 'b.txt');
    },
  );

  testWidgets(
    'before a repaint a reorder can still confirm the same visible file',
    (tester) async {
      await mount(tester);
      await tester.sendKeyEvent(LogicalKeyboardKey.arrowDown);
      await tester.pumpAndSettle();
      await work.open('b.txt');
      await tester.sendKeyEvent(LogicalKeyboardKey.enter);
      await tester.pumpAndSettle();
      opened(tester, 'a.txt', reads: 2);
    },
  );

  testWidgets(
    'the original selected draft survives a directory change and immediate Enter',
    (tester) async {
      await mount(tester, tabs: ['a.txt']);
      final draft = work.current!;
      draft.text.text = 'unsaved';
      await tester.pumpAndSettle();
      await work.browse('src');
      await tester.sendKeyEvent(LogicalKeyboardKey.enter);
      await tester.pumpAndSettle();
      opened(tester, 'a.txt');
      expect(work.current, same(draft));
      expect(work.directory, 'src');
      expect(draft.dirty, isTrue);
      expect(draft.text.text, 'unsaved');
    },
  );

  testWidgets(
    'a held tab survives unrelated host updates and retains the original draft',
    (tester) async {
      await mount(tester, tabs: ['a.txt', 'b.txt']);
      final draft = work.tabs.first;
      final gesture = await tester.startGesture(
        tester.getCenter(_key('finder.item.a.txt')),
      );
      await tester.pump(const Duration(milliseconds: 25));
      draft.text.text = 'still editing';
      work.setEditorFont(draft, 17);
      await tester.pump();
      await gesture.up();
      await tester.pumpAndSettle();
      opened(tester, 'a.txt', reads: 2);
      expect(work.current, same(draft));
      expect(draft.text.text, 'still editing');
      expect(draft.dirty, isTrue);
    },
  );

  testWidgets(
    'a fresh tap can read the repainted file after its old tab was closed',
    (tester) async {
      await mount(tester, tabs: ['a.txt']);
      final old = work.current!;
      expect(work.close(old), isTrue);
      await tester.pumpAndSettle();
      await tester.tap(_key('finder.item.a.txt'));
      await tester.pumpAndSettle();
      opened(tester, 'a.txt', reads: 2);
      expect(work.current, isNot(same(old)));
    },
  );

  testWidgets('the discarded picker ignores its old Go and tap handlers', (
    tester,
  ) async {
    await mount(tester);
    final go = tester.widget<TextField>(_input).onSubmitted!;
    final tap = tester.widget<InkWell>(_key('finder.item.a.txt')).onTap!;
    await tester.binding.handlePopRoute();
    await tester.pumpAndSettle();
    expect(_key('finder'), findsNothing);
    go('');
    tap();
    await tester.pumpAndSettle();
    expect(work.tabs, isEmpty);
    expect(work.directory, '');
    expect(files.reads, 0);
    expect(files.writes, 0);
    expect(tester.takeException(), isNull);
  });

  testWidgets(
    'an old accessibility action cannot activate the newly shown file',
    (tester) async {
      await mount(tester, tabs: ['a.txt']);
      final old = work.current!;
      VoidCallback action() => tester
          .widget<Semantics>(
            find.byWidgetPredicate(
              (widget) =>
                  widget is Semantics &&
                  widget.properties.label ==
                      (work.tabs.isEmpty ? 'a.txt，文件' : 'a.txt，已打开') &&
                  widget.properties.onTap != null,
            ),
          )
          .properties
          .onTap!;
      final previous = action();
      expect(work.close(old), isTrue);
      await tester.pumpAndSettle();
      previous();
      await tester.pumpAndSettle();
      expect(files.reads, 1);
      expect(work.tabs, isEmpty);
      action()();
      await tester.pumpAndSettle();
      opened(tester, 'a.txt', reads: 2);
    },
  );

  testWidgets(
    'a folder preview must paint before another Enter can read its first result',
    (tester) async {
      await mount(tester);
      await tester.sendKeyEvent(LogicalKeyboardKey.enter);
      await tester.sendKeyEvent(LogicalKeyboardKey.enter);
      await tester.pumpAndSettle();
      expect(_key('finder.item.src/main.dart'), findsOneWidget);
      expect(work.directory, '');
      expect(files.reads, 0);
      await tester.sendKeyEvent(LogicalKeyboardKey.enter);
      await tester.pumpAndSettle();
      opened(tester, 'src/main.dart');
      expect(work.directory, 'src');
    },
  );
}

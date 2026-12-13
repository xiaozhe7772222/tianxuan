import 'package:flutter/services.dart' show LogicalKeyboardKey;
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:tianxuan_flutter_ui/tianxuan_flutter_ui.dart';

import 'support/memory_files.dart';

Finder _key(String name) => find.byKey(ValueKey('ide.' + name));

bool _focused(Finder target) {
  final focus = FocusManager.instance.primaryFocus?.context;
  if (focus == null || target.evaluate().isEmpty) return false;
  final root = target.evaluate().single;
  var inside = identical(focus, root);
  focus.visitAncestorElements((ancestor) {
    inside = inside || identical(ancestor, root);
    return !inside;
  });
  return inside;
}

void main() {
  late MemoryFiles files;
  late WorkspaceController work;
  late EditorBuffer a;
  late EditorBuffer b;

  Future<void> press(
    WidgetTester tester,
    LogicalKeyboardKey key, {
    LogicalKeyboardKey? modifier,
  }) async {
    if (modifier != null) await tester.sendKeyDownEvent(modifier);
    await tester.sendKeyEvent(key);
    if (modifier != null) await tester.sendKeyUpEvent(modifier);
    await tester.pumpAndSettle();
  }

  Future<void> shortcut(
    WidgetTester tester,
    LogicalKeyboardKey key, {
    bool meta = false,
  }) => press(
    tester,
    key,
    modifier: meta
        ? LogicalKeyboardKey.metaLeft
        : LogicalKeyboardKey.controlLeft,
  );
  bool focused(WidgetTester tester, String field) =>
      tester.widget<TextField>(_key(field)).focusNode!.hasPrimaryFocus;

  Future<void> mount(WidgetTester tester, {double width = 1080}) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = Size(width, 720);
    files = MemoryFiles();
    work = WorkspaceController(project: 'desk', files: files);
    addTearDown(() {
      work.dispose();
      tester.view.resetPhysicalSize();
      tester.view.resetDevicePixelRatio();
    });
    await work.open('a.txt');
    a = work.current!..text.text = 'draft A';
    await work.open('b.txt');
    b = work.current!..text.text = 'draft B';
    work.select(a);
    await tester.pumpWidget(MaterialApp(home: IdeShell(controller: work)));
    await tester.pumpAndSettle();
    await tester.showKeyboard(_key('text'));
    a.text.selection = const TextSelection.collapsed(offset: 3);
    await tester.pumpAndSettle();
    expect(focused(tester, 'text'), isTrue);
  }

  Future<void> quick(WidgetTester tester, {bool meta = false}) async {
    await shortcut(tester, LogicalKeyboardKey.keyP, meta: meta);
    expect(focused(tester, 'finder.input'), isTrue);
    expect(focused(tester, 'text'), isFalse);
  }

  Future<void> leave(WidgetTester tester) async {
    await press(tester, LogicalKeyboardKey.escape);
    expect(_key('finder'), findsNothing);
  }

  Future<Finder> tabToFile(WidgetTester tester) async {
    final row = _key('file.b.txt');
    for (var i = 0; i < 32 && !_focused(row); i++) {
      await press(tester, LogicalKeyboardKey.tab);
    }
    expect(_focused(row), isTrue);
    return row;
  }

  for (final scenario in [
    'Escape',
    'pre-paint Escape',
    'Escape from nested search',
    'close',
    'Back',
    'shortcut before repaint',
    'touch before repaint',
  ]) {
    for (final reopen in [false, true]) {
      final target = reopen
          ? 'a new buffer at the same path'
          : 'a different dirty tab';
      testWidgets(
        'Quick Open $scenario does not transfer focus and Save to $target',
        (tester) async {
          await mount(tester, width: reopen ? 320 : 1080);
          if (scenario == 'Escape from nested search') {
            await shortcut(tester, LogicalKeyboardKey.keyF, meta: reopen);
            expect(focused(tester, 'inFile.query'), isTrue);
          }
          // When opening before repaint the old editor still has focus,
          // even though the model already points to the replacement.
          final beforeLaunch =
              scenario == 'shortcut before repaint' ||
              scenario == 'touch before repaint';
          if (!beforeLaunch) {
            await quick(tester, meta: reopen);
          }
          if (reopen) {
            expect(work.close(a, discard: true), isTrue);
            await work.open('a.txt');
            work.current!.text.text = 'new draft A';
          } else {
            work.select(b);
          }
          final other = work.current!;
          expect(other, isNot(same(a)));
          final before = other.text.value;
          if (scenario == 'shortcut before repaint') {
            await quick(tester, meta: reopen);
          } else if (scenario == 'touch before repaint') {
            await tester.tap(_key('find'));
            await tester.pumpAndSettle();
          } else if (scenario != 'pre-paint Escape') {
            await tester.pumpAndSettle();
          }
          expect(focused(tester, 'finder.input'), isTrue);
          tester.testTextInput.log.clear();
          switch (scenario) {
            case 'close':
              await tester.tap(_key('finder.close'));
            case 'Back':
              await tester.binding.handlePopRoute();
            default:
              await tester.sendKeyEvent(LogicalKeyboardKey.escape);
          }
          await tester.pumpAndSettle();
          expect(_key('finder'), findsNothing);
          expect(_key('inFile.query'), findsNothing);
          expect(files.writes, 0);
          final transferred = focused(tester, 'text');
          await shortcut(tester, LogicalKeyboardKey.keyS, meta: reopen);
          expect(
            (
              transferred,
              files.writes,
              files.data['a.txt'],
              files.data['b.txt'],
            ),
            (false, 0, 'alpha', 'beta'),
          );
          expect(work.current, same(other));
          expect(other.text.value, before);
          expect(other.dirty, isTrue);
          expect(tester.testTextInput.isVisible, isFalse);
          expect(
            tester.testTextInput.log.where(
              (call) =>
                  call.method == 'TextInput.setEditingState' &&
                  call.arguments['text'] == before.text,
            ),
            isEmpty,
          );
          expect(files.reads, reopen ? 3 : 2);
          // The replacement editor still accepts a fresh, explicit focus.
          await tester.showKeyboard(_key('text'));
          await tester.pumpAndSettle();
          expect(focused(tester, 'text'), isTrue);
          await shortcut(tester, LogicalKeyboardKey.keyS, meta: reopen);
          expect(files.writes, 1);
          expect(files.data[other.path], before.text);
          expect(tester.takeException(), isNull);
        },
      );
    }
  }

  testWidgets(
    'Quick Open cannot revive an editor activation after a same-frame round trip',
    (tester) async {
      await mount(tester);
      await quick(tester);
      work.select(b);
      work.select(a);
      await leave(tester);
      final transferred = focused(tester, 'text');
      await shortcut(tester, LogicalKeyboardKey.keyS);
      expect(
        (transferred, files.writes, files.data['a.txt'], files.data['b.txt']),
        (false, 0, 'alpha', 'beta'),
      );
      expect(work.current, same(a));
      expect(a.text.selection.extentOffset, 3);
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets(
    'directory preview and Alt+Up restore the same selected editor on Escape',
    (tester) async {
      await mount(tester);
      await quick(tester);
      await tester.enterText(_key('finder.input'), 'src');
      await tester.pumpAndSettle();
      await press(tester, LogicalKeyboardKey.enter);
      expect(_key('finder.item.src/main.dart'), findsOneWidget);
      await press(
        tester,
        LogicalKeyboardKey.arrowUp,
        modifier: LogicalKeyboardKey.altLeft,
      );
      expect(_key('finder.folder.src'), findsOneWidget);
      await leave(tester);
      expect(focused(tester, 'text'), isTrue);
      expect(work.current, same(a));
      expect(a.text.selection.extentOffset, 3);
      await shortcut(tester, LogicalKeyboardKey.keyS);
      expect(files.data['a.txt'], 'draft A');
      expect(files.data['b.txt'], 'beta');
      expect(files.writes, 1);
    },
  );

  testWidgets(
    'nested file search regains focus first and a second Escape returns to the editor',
    (tester) async {
      await mount(tester, width: 740);
      await shortcut(tester, LogicalKeyboardKey.keyF);
      expect(focused(tester, 'inFile.query'), isTrue);
      await tester.enterText(_key('inFile.query'), 'draft');
      await tester.pumpAndSettle();
      await quick(tester, meta: true);
      await leave(tester);
      expect(focused(tester, 'inFile.query'), isTrue);
      expect(focused(tester, 'text'), isFalse);
      await shortcut(tester, LogicalKeyboardKey.keyS, meta: true);
      expect(files.writes, 0);
      await press(tester, LogicalKeyboardKey.escape);
      expect(focused(tester, 'text'), isTrue);
      await shortcut(tester, LogicalKeyboardKey.keyS, meta: true);
      expect(files.data['a.txt'], 'draft A');
      expect(files.writes, 1);
    },
  );

  testWidgets(
    'a live editor retains focus after Escape across a folder change and fold',
    (tester) async {
      await mount(tester);
      await quick(tester);
      work.setEditorFont(a, 17);
      await work.browse('src');
      tester.view.physicalSize = const Size(320, 700);
      await tester.pumpAndSettle();
      await leave(tester);
      expect(focused(tester, 'text'), isTrue);
      expect(work.current, same(a));
      expect(a.text.selection.extentOffset, 3);
      await shortcut(tester, LogicalKeyboardKey.keyS);
      expect(files.data['a.txt'], 'draft A');
      expect(files.writes, 1);
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets(
    'a focused explorer row regains keyboard ownership instead of the editor',
    (tester) async {
      await mount(tester);
      final row = await tabToFile(tester);
      await quick(tester);
      await leave(tester);
      expect(_focused(row), isTrue);
      expect(focused(tester, 'text'), isFalse);
      await shortcut(tester, LogicalKeyboardKey.keyS);
      expect(files.writes, 0);
      await press(tester, LogicalKeyboardKey.enter);
      expect(work.current, same(b));
      expect(focused(tester, 'text'), isTrue);
      await shortcut(tester, LogicalKeyboardKey.keyS);
      expect(files.writes, 1);
      expect(files.data['a.txt'], 'alpha');
      expect(files.data['b.txt'], 'draft B');
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets(
    'an explicit keyboard pick still focuses the chosen tab after a host switch',
    (tester) async {
      await mount(tester, width: 320);
      await quick(tester, meta: true);
      work.select(b);
      await tester.pumpAndSettle();
      await tester.enterText(_key('finder.input'), 'b.txt');
      await tester.pumpAndSettle();
      await press(tester, LogicalKeyboardKey.numpadEnter);
      expect(_key('finder'), findsNothing);
      expect(work.current, same(b));
      expect(focused(tester, 'text'), isTrue);
      await shortcut(tester, LogicalKeyboardKey.keyS, meta: true);
      expect(files.data['a.txt'], 'alpha');
      expect(files.data['b.txt'], 'draft B');
      expect(files.reads, 2);
      expect(files.writes, 1);
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets(
    'touch cancellation preserves a focused live buffer and its selection',
    (tester) async {
      await mount(tester, width: 320);
      a.text.selection = const TextSelection(baseOffset: 1, extentOffset: 4);
      await tester.pumpAndSettle();
      final before = a.text.value;
      await tester.tap(_key('find'));
      await tester.pumpAndSettle();
      expect(focused(tester, 'finder.input'), isTrue);
      await tester.tap(_key('finder.close'));
      await tester.pumpAndSettle();
      expect(_key('finder'), findsNothing);
      expect(focused(tester, 'text'), isTrue);
      expect(a.text.value, before);
      expect(files.writes, 0);
      await shortcut(tester, LogicalKeyboardKey.keyS);
      expect(files.writes, 1);
      expect(files.data['a.txt'], 'draft A');
      expect(tester.takeException(), isNull);
    },
  );

  for (final removed in [false, true]) {
    final state = removed ? 'removed' : 'still present';
    testWidgets(
      'a tab change does not give the editor focus when the origin row is $state',
      (tester) async {
        await mount(tester);
        final row = await tabToFile(tester);
        await quick(tester);
        work.select(b);
        if (removed) await work.browse('src');
        await tester.pumpAndSettle();
        await leave(tester);
        expect(_focused(row), !removed);
        expect(focused(tester, 'text'), isFalse);
        await shortcut(tester, LogicalKeyboardKey.keyS);
        expect(files.writes, 0);
        expect(work.current, same(b));
        expect(b.dirty, isTrue);
        expect(tester.takeException(), isNull);
      },
    );
  }
}

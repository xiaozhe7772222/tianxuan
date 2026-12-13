import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:tianxuan_flutter_ui/tianxuan_flutter_ui.dart';

import 'support/memory_files.dart';

Finder _key(String name) => find.byKey(ValueKey('ide.' + name));
Finder _hint(String text) => find.text(text, findRichText: true);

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

  Future<void> mount(
    WidgetTester tester, {
    double width = 390,
    IdeSurfaces surfaces = const IdeSurfaces(),
  }) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = Size(width, 720);
    files = MemoryFiles();
    work = WorkspaceController(project: 'check', files: files);
    addTearDown(() {
      work.dispose();
      tester.view.resetDevicePixelRatio();
      tester.view.resetPhysicalSize();
      tester.view.resetViewInsets();
    });
    await tester.pumpWidget(
      MaterialApp(
        home: IdeShell(controller: work, surfaces: surfaces),
      ),
    );
    await tester.pumpAndSettle();
  }

  Future<void> press(WidgetTester tester, String name) async {
    await tester.tap(_key(name));
    await tester.pumpAndSettle();
  }

  Future<void> key(
    WidgetTester tester,
    LogicalKeyboardKey code, {
    LogicalKeyboardKey? modifier,
  }) async {
    if (modifier != null) await tester.sendKeyDownEvent(modifier);
    await tester.sendKeyEvent(code);
    if (modifier != null) await tester.sendKeyUpEvent(modifier);
    await tester.pumpAndSettle();
  }

  Future<void> tabTo(WidgetTester tester, String name) async {
    for (var n = 0; n < 22 && !_focused(_key(name)); n++) {
      await key(tester, LogicalKeyboardKey.tab);
    }
    expect(_focused(_key(name)), isTrue, reason: 'Cannot reach ' + name);
  }

  Future<void> saveByKey(WidgetTester tester) => key(
    tester,
    LogicalKeyboardKey.keyS,
    modifier: LogicalKeyboardKey.controlLeft,
  );

  bool editorFocused(WidgetTester tester) =>
      tester.widget<TextField>(_key('text')).focusNode!.hasPrimaryFocus;

  const searchHint = '快速打开（Ctrl+P / ⌘P）';

  testWidgets(
    'UI-9 regression: Tab shows the shortcut; Escape hides only its hint',
    (tester) async {
      await mount(tester);
      await tabTo(tester, 'find');
      expect(_hint(searchHint), findsOneWidget);
      await key(tester, LogicalKeyboardKey.escape);
      expect(_hint(searchHint), findsNothing);
      expect(_focused(_key('find')), isTrue);
      expect(_key('finder'), findsNothing);
      await key(tester, LogicalKeyboardKey.tab);
      expect(_focused(_key('runtime')), isTrue);
      expect(_hint('运行环境，尚未收到宿主检测结果'), findsOneWidget);
      await key(
        tester,
        LogicalKeyboardKey.tab,
        modifier: LogicalKeyboardKey.shiftLeft,
      );
      expect(_hint('运行环境，尚未收到宿主检测结果'), findsNothing);
      expect(_hint(searchHint), findsOneWidget);
      await press(tester, 'file.src');
      await tabTo(tester, 'file.src/main.dart');
      expect(_hint('src/main.dart'), findsOneWidget);
      await key(tester, LogicalKeyboardKey.escape);
      expect(_hint('src/main.dart'), findsNothing);
      final row = tester.getRect(_key('file.src/main.dart'));
      await tester.longPressAt(Offset(row.left + 18, row.center.dy));
      await tester.pumpAndSettle();
      expect(_hint('src/main.dart'), findsOneWidget);
      expect(files.reads, 0);
      await tester.pump(const Duration(seconds: 3));
      await tester.pumpAndSettle();
    },
  );

  testWidgets(
    'UI-9 regression: Enter in the explorer hands input to the opened editor',
    (tester) async {
      await mount(tester);
      await tabTo(tester, 'file.a.txt');
      await key(tester, LogicalKeyboardKey.enter);
      expect(work.current!.path, 'a.txt');
      expect(editorFocused(tester), isTrue);
      tester.testTextInput.enterText('keyboard draft');
      await tester.pumpAndSettle();
      await saveByKey(tester);
      expect(files.data['a.txt'], 'keyboard draft');
      expect(files.reads, 1);
      expect(files.writes, 1);
      tester.testTextInput.enterText('not saved by focus');
      await tester.pumpAndSettle();
      await tabTo(tester, 'save');
      expect(_hint('保存（Ctrl+S / ⌘S）'), findsOneWidget);
      expect(files.writes, 1);
      expect(work.current!.dirty, isTrue);
      await key(tester, LogicalKeyboardKey.enter);
      expect(files.writes, 2);
      await press(tester, 'close');
      tester.view.physicalSize = const Size(960, 720);
      await tester.pumpAndSettle();
      await tabTo(tester, 'openFirst');
      await key(tester, LogicalKeyboardKey.numpadEnter);
      expect(editorFocused(tester), isTrue);
      tester.testTextInput.enterText('meta save');
      await tester.pumpAndSettle();
      await key(
        tester,
        LogicalKeyboardKey.keyS,
        modifier: LogicalKeyboardKey.metaLeft,
      );
      expect(files.data['a.txt'], 'meta save');
      await tabTo(tester, 'file.b.txt');
      await key(tester, LogicalKeyboardKey.space);
      expect(work.current!.path, 'b.txt');
      expect(editorFocused(tester), isTrue);
      expect(files.reads, 3);
    },
  );

  testWidgets(
    'UI-9 regression: continue after system back accepts Ctrl+S without retapping',
    (tester) async {
      await mount(tester);
      await press(tester, 'file.a.txt');
      await tester.enterText(_key('text'), 'resume');
      work.current!.text.selection = const TextSelection.collapsed(offset: 2);
      await tester.pumpAndSettle();
      await tester.binding.handlePopRoute();
      await tester.pumpAndSettle();
      await tester.tap(find.text('继续编辑'));
      await tester.pumpAndSettle();
      await saveByKey(tester);
      expect(files.writes, 1);
      expect(files.data['a.txt'], 'resume');
      expect(editorFocused(tester), isTrue);
      expect(work.current!.text.selection.baseOffset, 2);
    },
  );

  testWidgets(
    'touch: long press shows hints without opening dialogs or reading files',
    (tester) async {
      await mount(tester);
      for (final entry in {
        'find': searchHint,
        'runtime': '运行环境，尚未收到宿主检测结果',
      }.entries) {
        await tester.longPress(_key(entry.key));
        await tester.pumpAndSettle();
        expect(_hint(entry.value), findsOneWidget);
        expect(_key('finder'), findsNothing);
        expect(_key('runtime.dialog'), findsNothing);
        expect(tester.testTextInput.isVisible, isFalse);
        await tester.pump(const Duration(seconds: 3));
        await tester.pumpAndSettle();
        expect(_hint(entry.value), findsNothing);
      }
      expect(files.reads, 0);
      expect(files.writes, 0);
    },
  );

  testWidgets(
    'touch: selection and closing overlays never focus an idle editor',
    (tester) async {
      await mount(tester, width: 320);
      await tester.sendKeyDownEvent(LogicalKeyboardKey.space);
      await press(tester, 'file.a.txt');
      await tester.sendKeyUpEvent(LogicalKeyboardKey.space);
      void expectIdle() {
        expect(editorFocused(tester), isFalse);
        expect(tester.testTextInput.isVisible, isFalse);
      }

      expectIdle();
      await press(tester, 'runtime');
      await press(tester, 'runtime.close');
      expectIdle();
      await press(tester, 'find');
      await press(tester, 'finder.close');
      expectIdle();
      await press(tester, 'find');
      await press(tester, 'finder.item.b.txt');
      expect(work.current!.path, 'b.txt');
      expectIdle();
      work.current!.text.text = 'dirty, not focused';
      await tester.pumpAndSettle();
      await tester.binding.handlePopRoute();
      await tester.pumpAndSettle();
      await tester.tap(find.text('继续编辑'));
      await tester.pumpAndSettle();
      expectIdle();
      await saveByKey(tester);
      expect(files.writes, 0);
    },
  );

  testWidgets(
    'canceling inspector and finder restores the existing field, not another scope',
    (tester) async {
      final terminal = FocusNode();
      addTearDown(terminal.dispose);
      await mount(
        tester,
        surfaces: IdeSurfaces(
          terminal: (_, session) =>
              TextField(focusNode: terminal, key: const ValueKey('host.input')),
        ),
      );
      await press(tester, 'file.a.txt');
      await tester.enterText(_key('text'), 'stay');
      await key(
        tester,
        LogicalKeyboardKey.keyP,
        modifier: LogicalKeyboardKey.controlLeft,
      );
      await key(tester, LogicalKeyboardKey.escape);
      expect(editorFocused(tester), isTrue);
      await press(tester, 'runtime');
      await key(tester, LogicalKeyboardKey.escape);
      expect(editorFocused(tester), isTrue);
      await press(tester, 'panel.terminal');
      await tester.tap(find.byKey(const ValueKey('host.input')));
      await tester.pumpAndSettle();
      await press(tester, 'find');
      await key(tester, LogicalKeyboardKey.escape);
      expect(terminal.hasPrimaryFocus, isTrue);
      await saveByKey(tester);
      expect(files.writes, 0);
      expect(work.current!.dirty, isTrue);
    },
  );

  testWidgets(
    'a slow keyboard open must not steal focus after the user tabs away',
    (tester) async {
      await mount(tester);
      await tabTo(tester, 'file.a.txt');
      files.delayOpens = true;
      await tester.sendKeyEvent(LogicalKeyboardKey.enter);
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 300));
      await tester.sendKeyEvent(LogicalKeyboardKey.tab);
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 300));
      final before = FocusManager.instance.primaryFocus;
      expect(_focused(_key('find')), isTrue);
      files.opens.single.complete(MemoryDocument(files, 'a.txt', 'loaded'));
      await tester.pumpAndSettle();
      expect(editorFocused(tester), isFalse);
      expect(FocusManager.instance.primaryFocus, same(before));
      expect(work.current!.text.text, 'loaded');
    },
  );

  testWidgets(
    'closing an old pending buffer cannot focus a new buffer with the same path',
    (tester) async {
      await mount(tester);
      await tabTo(tester, 'file.a.txt');
      files.delayOpens = true;
      await tester.sendKeyEvent(LogicalKeyboardKey.enter);
      await tester.pump();
      expect(work.close(work.current!), isTrue);
      files.delayOpens = false;
      await work.open('a.txt');
      await tester.pumpAndSettle();
      files.opens.single.complete(MemoryDocument(files, 'a.txt', 'old'));
      await tester.pumpAndSettle();
      expect(work.current!.text.text, 'alpha');
      expect(editorFocused(tester), isFalse);
    },
  );

  testWidgets(
    'tooltips added by the IDE do not change the host surface theme',
    (tester) async {
      bool? showOnFocus;
      await mount(
        tester,
        surfaces: IdeSurfaces(
          terminal: (context, session) {
            showOnFocus = TooltipTheme.of(context).showOnFocus;
            return IconButton(
              tooltip: 'host-only',
              onPressed: () {},
              icon: const Icon(Icons.search),
            );
          },
        ),
      );
      await press(tester, 'panel.terminal');
      expect(showOnFocus, isNot(isTrue));
      expect(find.byTooltip('host-only'), findsOneWidget);
    },
  );

  testWidgets(
    'a slow direct open under the inspector does not take its focus',
    (tester) async {
      await mount(tester);
      await tabTo(tester, 'file.a.txt');
      files.delayOpens = true;
      await tester.sendKeyEvent(LogicalKeyboardKey.enter);
      await tester.pump();
      await tester.tap(_key('runtime'));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 350));
      files.opens.single.complete(MemoryDocument(files, 'a.txt', 'loaded'));
      await tester.pumpAndSettle();
      expect(_key('runtime.dialog'), findsOneWidget);
      await press(tester, 'runtime.close');
      expect(work.current!.text.text, 'loaded');
      expect(editorFocused(tester), isFalse);
      expect(tester.testTextInput.isVisible, isFalse);
      expect(files.writes, 0);
    },
  );
}

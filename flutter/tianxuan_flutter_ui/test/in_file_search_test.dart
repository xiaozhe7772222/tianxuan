import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:tianxuan_flutter_ui/tianxuan_flutter_ui.dart';

import 'support/memory_files.dart';

Finder _key(String name) => find.byKey(ValueKey('ide.' + name));

void main() {
  late MemoryFiles files;
  late WorkspaceController work;
  late EditorBuffer source;
  late int exits;

  Future<void> mount(
    WidgetTester tester, {
    double width = 960,
    String body = 'one two one',
    bool dirty = false,
    IdeSurfaces surfaces = const IdeSurfaces(),
  }) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = Size(width, 600);
    files = MemoryFiles()..data['a.txt'] = dirty ? 'old' : body;
    work = WorkspaceController(project: 'find', files: files);
    exits = 0;
    addTearDown(() {
      work.dispose();
      tester.view.resetDevicePixelRatio();
      tester.view.resetPhysicalSize();
      tester.view.resetViewInsets();
      tester.platformDispatcher.clearTextScaleFactorTestValue();
    });
    await work.open('a.txt');
    source = work.current!;
    if (dirty) source.text.text = body;
    await tester.pumpWidget(
      MaterialApp(
        home: IdeShell(
          controller: work,
          surfaces: surfaces,
          onExit: () => exits++,
        ),
      ),
    );
    await tester.pumpAndSettle();
  }

  Future<void> press(
    WidgetTester tester,
    LogicalKeyboardKey key, {
    LogicalKeyboardKey? modifier,
  }) async {
    if (modifier != null) await tester.sendKeyDownEvent(modifier);
    await tester.sendKeyEvent(key);
    if (modifier != null) await tester.sendKeyUpEvent(modifier);
    await tester.pumpAndSettle();
    expect(tester.takeException(), isNull);
  }

  Future<void> tap(WidgetTester tester, String name) async {
    expect(_key(name).hitTestable(), findsOneWidget);
    await tester.tap(_key(name));
    await tester.pumpAndSettle();
    expect(tester.takeException(), isNull);
  }

  Future<void> query(WidgetTester tester, String needle) async {
    expect(_key('inFile.query'), findsOneWidget);
    await tester.enterText(_key('inFile.query'), needle);
    await tester.pumpAndSettle();
    expect(tester.takeException(), isNull);
  }

  void unchanged(String body, {bool dirty = false}) {
    expect(work.current, same(source));
    expect(source.text.text, body);
    expect(source.dirty, dirty);
    expect(files.data['a.txt'], dirty ? 'old' : body);
    expect(files.writes, 0);
    expect(files.reads, 1);
    expect(exits, 0);
  }

  testWidgets('touch finds literal text in the live draft, not the file list', (
    tester,
  ) async {
    const body = 'A.*a\nfoo.* A.*';
    await mount(tester, body: body, dirty: true);
    expect(find.byTooltip('文件内查找（Ctrl+F / ⌘F）'), findsOneWidget);
    await tap(tester, 'inFile');
    await query(tester, '.*');
    expect(find.text('1/3'), findsOneWidget);
    expect(_key('finder'), findsNothing);
    await tap(tester, 'inFile.previous');
    expect(find.text('3/3'), findsOneWidget);
    await tap(tester, 'inFile.next');
    expect(find.text('1/3'), findsOneWidget);
    await tap(tester, 'inFile.next');
    expect(find.bySemanticsLabel('第 2 处，共 3 处，第 2 行，第 4 列'), findsOneWidget);
    await tap(tester, 'inFile.close');
    expect(source.text.selection.start, body.indexOf('.*', 3));
    expect(source.text.selection.textInside(body), '.*');
    expect(tester.testTextInput.isVisible, isFalse);
    unchanged(body, dirty: true);
  });

  for (final modifier in [
    LogicalKeyboardKey.controlLeft,
    LogicalKeyboardKey.metaLeft,
  ]) {
    testWidgets(
      'keyboard $modifier + F, Enter, Shift+Enter, Escape restore editing',
      (tester) async {
        await mount(tester);
        await tester.showKeyboard(_key('text'));
        await press(tester, LogicalKeyboardKey.keyF, modifier: modifier);
        await query(tester, 'one');
        await press(tester, LogicalKeyboardKey.enter);
        expect(find.text('2/2'), findsOneWidget);
        await press(
          tester,
          LogicalKeyboardKey.enter,
          modifier: LogicalKeyboardKey.shiftLeft,
        );
        expect(find.text('1/2'), findsOneWidget);
        await press(tester, LogicalKeyboardKey.numpadEnter);
        await press(tester, LogicalKeyboardKey.keyF, modifier: modifier);
        final field = tester.widget<TextField>(_key('inFile.query'));
        expect(field.controller!.selection.textInside('one'), 'one');
        await press(tester, LogicalKeyboardKey.escape);
        expect(_key('inFile.query'), findsNothing);
        expect(
          source.text.selection,
          const TextSelection(baseOffset: 8, extentOffset: 11),
        );
        expect(
          tester.widget<TextField>(_key('text')).focusNode!.hasFocus,
          isTrue,
        );
        unchanged('one two one');
      },
    );
  }

  testWidgets(
    'empty and missing queries keep the previous selection; Back closes only find',
    (tester) async {
      await mount(tester, dirty: true);
      const range = TextSelection(baseOffset: 1, extentOffset: 4);
      source.text.selection = range;
      await tap(tester, 'inFile');
      await query(tester, 'one');
      await query(tester, 'ONE');
      expect(find.text('0/0'), findsOneWidget);
      for (final control in ['next', 'previous']) {
        expect(
          tester.widget<IconButton>(_key('inFile.' + control)).onPressed,
          isNull,
        );
      }
      await query(tester, '');
      await tester.binding.handlePopRoute();
      await tester.pumpAndSettle();
      expect(_key('inFile.query'), findsNothing);
      expect(find.text('保存修改？'), findsNothing);
      expect(source.text.selection, range);
      unchanged('one two one', dirty: true);
    },
  );

  testWidgets(
    'a remote corner of the document is actually in view before closing',
    (tester) async {
      final body = 'top\n' * 84 + 'wide ' * 60 + '目标\nbottom';
      await mount(tester, width: 320, body: body);
      await tap(tester, 'inFile');
      await query(tester, '目标');
      final editor = tester.state<EditableTextState>(
        find.descendant(of: _key('text'), matching: find.byType(EditableText)),
      );
      final render = editor.renderEditable;
      final offset = body.indexOf('目标');
      final match = TextSelection(baseOffset: offset, extentOffset: offset + 2);
      final box = render.getBoxesForSelection(match).first.toRect();
      final viewport = tester.getRect(_key('horizontal'));
      expect(viewport.contains(render.localToGlobal(box.center)), isTrue);
      expect(
        find.bySemanticsLabel('第 1 处，共 1 处，第 85 行，第 301 列'),
        findsOneWidget,
      );
      await tap(tester, 'inFile.close');
      expect(source.text.selection, match);
      unchanged(body);
    },
  );

  testWidgets(
    'query survives rail, tree, split-width and 96dp post-inset transitions',
    (tester) async {
      await mount(tester, width: 1280);
      await tap(tester, 'inFile');
      await query(tester, 'one');
      tester.platformDispatcher.textScaleFactorTestValue = 1.6;
      tester.view.viewInsets = const FakeViewPadding(bottom: 304);
      for (final width in [320, 599, 600, 839, 840, 960, 1280]) {
        tester.view.physicalSize = Size(width.toDouble(), 400);
        await tester.pumpAndSettle();
        expect(tester.takeException(), isNull);
        for (final part in ['query', 'previous', 'next', 'close']) {
          expect(_key('inFile.' + part).hitTestable(), findsOneWidget);
        }
        await tap(tester, 'inFile.next');
        expect(
          tester.widget<TextField>(_key('inFile.query')).controller!.text,
          'one',
        );
      }
      await tap(tester, 'inFile.close');
      expect(source.text.selection.start, 8);
      unchanged('one two one');
    },
  );

  testWidgets(
    'editor and query composition own their keystrokes; soft search advances',
    (tester) async {
      await mount(tester, body: '甲 甲');
      await tester.showKeyboard(_key('text'));
      source.text.value = const TextEditingValue(
        text: '甲 甲',
        selection: TextSelection.collapsed(offset: 1),
        composing: TextRange(start: 0, end: 1),
      );
      await press(
        tester,
        LogicalKeyboardKey.keyF,
        modifier: LogicalKeyboardKey.controlLeft,
      );
      expect(_key('inFile.query'), findsNothing);
      source.text.clearComposing();
      await tap(tester, 'inFile');
      await query(tester, '甲');
      final controller = tester
          .widget<TextField>(_key('inFile.query'))
          .controller!;
      controller.value = const TextEditingValue(
        text: '甲',
        selection: TextSelection.collapsed(offset: 1),
        composing: TextRange(start: 0, end: 1),
      );
      await press(tester, LogicalKeyboardKey.enter);
      await press(tester, LogicalKeyboardKey.escape);
      expect(_key('inFile.query'), findsOneWidget);
      controller.clearComposing();
      await tester.pumpAndSettle();
      expect(find.text('1/2'), findsOneWidget);
      await tester.testTextInput.receiveAction(TextInputAction.search);
      await tester.pumpAndSettle();
      expect(find.text('2/2'), findsOneWidget);
      await tap(tester, 'inFile.close');
      expect(source.text.selection.start, 2);
      unchanged('甲 甲');
    },
  );

  testWidgets(
    'new text invalidates old positions; another tab does not inherit the query',
    (tester) async {
      await mount(tester);
      await tap(tester, 'inFile');
      await query(tester, 'one');
      await tap(tester, 'inFile.next');
      source.text.text = 'none left except this';
      await tester.pumpAndSettle();
      expect(find.text('1/1'), findsOneWidget);
      source.text.text = 'g';
      await tester.pumpAndSettle();
      expect(find.text('0/0'), findsOneWidget);
      await work.open('b.txt');
      await tester.pumpAndSettle();
      expect(_key('inFile.query'), findsNothing);
      expect(work.current!.path, 'b.txt');
      await tap(tester, 'inFile');
      expect(
        tester.widget<TextField>(_key('inFile.query')).controller!.text,
        '',
      );
      expect(source.text.text, 'g');
      expect(files.writes, 0);
      expect(files.reads, 2);
    },
  );

  testWidgets(
    'a host surface keeps Ctrl+F; Ctrl+P still opens only the file picker',
    (tester) async {
      final terminal = FocusNode();
      addTearDown(terminal.dispose);
      await mount(
        tester,
        width: 1280,
        surfaces: IdeSurfaces(
          terminal: (_, session) => TextField(focusNode: terminal),
        ),
      );
      await tap(tester, 'panel.terminal');
      terminal.requestFocus();
      await tester.pumpAndSettle();
      await press(
        tester,
        LogicalKeyboardKey.keyF,
        modifier: LogicalKeyboardKey.controlLeft,
      );
      expect(terminal.hasFocus, isTrue);
      expect(_key('inFile.query'), findsNothing);
      await tap(tester, 'panel.editor');
      await press(
        tester,
        LogicalKeyboardKey.keyP,
        modifier: LogicalKeyboardKey.controlLeft,
      );
      expect(_key('finder'), findsOneWidget);
      await tap(tester, 'finder.close');
      await press(
        tester,
        LogicalKeyboardKey.keyF,
        modifier: LogicalKeyboardKey.controlLeft,
      );
      expect(_key('inFile.query'), findsOneWidget);
      unchanged('one two one');
    },
  );

  testWidgets(
    'same-name project replacement drops the private search and all old highlights',
    (tester) async {
      await mount(tester);
      await tap(tester, 'inFile');
      await query(tester, 'private-query');
      final other = WorkspaceController(project: 'find', files: MemoryFiles());
      addTearDown(other.dispose);
      await other.open('a.txt');
      await tester.pumpWidget(MaterialApp(home: IdeShell(controller: other)));
      await tester.pumpAndSettle();
      expect(tester.takeException(), isNull);
      expect(_key('inFile.query'), findsNothing);
      expect(find.text('private-query'), findsNothing);
      expect(other.current!.text.text, 'alpha');
      expect(files.writes, 0);
    },
  );
}

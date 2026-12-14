import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:tianxuan_flutter_ui/tianxuan_flutter_ui.dart';

import 'support/memory_files.dart';

Finder _key(String name) => find.byKey(ValueKey('ide.' + name));

void main() {
  late WorkspaceController work;
  late MemoryFiles files;
  late EditorBuffer buffer;
  late int exits;

  Future<void> mount(
    WidgetTester tester,
    String body, {
    double width = 960,
    bool dirty = false,
    IdeSurfaces surfaces = const IdeSurfaces(),
  }) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = Size(width, 720);
    exits = 0;
    files = MemoryFiles()..data['a.txt'] = dirty ? 'base' : body;
    work = WorkspaceController(project: 'lines', files: files);
    addTearDown(() {
      work.dispose();
      tester.view.resetDevicePixelRatio();
      tester.view.resetPhysicalSize();
      tester.view.resetViewInsets();
      tester.platformDispatcher.clearTextScaleFactorTestValue();
    });
    await work.open('a.txt');
    buffer = work.current!;
    if (dirty) buffer.text.text = body;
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

  Future<void> tap(WidgetTester tester, String control) async {
    expect(_key(control).hitTestable(), findsOneWidget);
    await tester.tap(_key(control));
    await tester.pumpAndSettle();
    expect(tester.takeException(), isNull);
  }

  Future<void> key(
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

  Future<void> enter(WidgetTester tester, String number) async {
    expect(_key('line.input'), findsOneWidget);
    await tester.enterText(_key('line.input'), number);
    await tester.pumpAndSettle();
    expect(tester.takeException(), isNull);
  }

  Future<void> jump(WidgetTester tester, int number) async {
    await tap(tester, 'lines');
    await enter(tester, number.toString());
    await tap(tester, 'line.go');
    expect(_key('line.input'), findsNothing);
  }

  EditableTextState editor(WidgetTester tester) =>
      tester.state<EditableTextState>(
        find.descendant(of: _key('text'), matching: find.byType(EditableText)),
      );

  void at(WidgetTester tester, int offset) {
    expect(buffer.text.selection, TextSelection.collapsed(offset: offset));
    final render = editor(tester).renderEditable;
    final caret = render.getLocalRectForCaret(TextPosition(offset: offset));
    expect(
      tester
          .getRect(_key('horizontal'))
          .contains(render.localToGlobal(caret.center)),
      isTrue,
    );
  }

  void unchanged(String body, {bool dirty = false}) {
    expect(work.current, same(buffer));
    expect(buffer.text.text, body);
    expect(buffer.dirty, dirty);
    expect(files.data['a.txt'], dirty ? 'base' : body);
    expect(files.reads, 1);
    expect(files.writes, 0);
    expect(exits, 0);
  }

  List<double> paintedRows(WidgetTester tester) {
    final box = tester.renderObject<RenderBox>(_key('lines.paint'));
    final canvas = TestRecordingCanvas();
    box.paint(TestRecordingPaintingContext(canvas), Offset.zero);
    return [
      for (final call in canvas.invocations)
        if (call.invocation.memberName == #drawParagraph)
          (call.invocation.positionalArguments[1] as Offset).dy,
    ];
  }

  testWidgets(
    'UI-15b: touch navigates first, middle and trailing blank logical lines',
    (tester) async {
      const body = 'first\r\nb🧩\rX\n\nend\n';
      await mount(tester, body, dirty: true);
      expect(find.byTooltip('跳转到行（Ctrl+G / ⌘G）'), findsOneWidget);
      expect(find.text('5 行  18 字符'), findsOneWidget);
      for (final (number, offset) in [
        (1, 0),
        (2, 7),
        (3, 13),
        (4, 14),
        (5, 18),
      ]) {
        await jump(tester, number);
        at(tester, offset);
        expect(
          find.bySemanticsLabel('跳转到行，当前第 $number 行，共 5 行'),
          findsOneWidget,
        );
        expect(tester.testTextInput.isVisible, isFalse);
        unchanged(body, dirty: true);
      }
    },
  );

  testWidgets(
    'empty text still has exactly one row; invalid numbers are never clamped',
    (tester) async {
      await mount(tester, '');
      expect(paintedRows(tester), hasLength(1));
      await tap(tester, 'lines');
      for (final bad in [
        '',
        '0',
        '2',
        '-1',
        '1.2',
        '1e1',
        '0x1',
        'abc',
        '9999999999999999999999999',
      ]) {
        await enter(tester, bad);
        expect(tester.widget<IconButton>(_key('line.go')).onPressed, isNull);
        await key(tester, LogicalKeyboardKey.enter);
        expect(_key('line.input'), findsOneWidget);
        expect(buffer.text.selection.baseOffset, 0);
      }
      await enter(tester, '1');
      await tester.testTextInput.receiveAction(TextInputAction.go);
      await tester.pumpAndSettle();
      at(tester, 0);
      unchanged('');
    },
  );

  for (final modifier in [
    LogicalKeyboardKey.controlLeft,
    LogicalKeyboardKey.metaLeft,
  ]) {
    testWidgets(
      'line shortcut $modifier + G reaches the last row and returns to the editor',
      (tester) async {
        final body = List.generate(150, (i) => 'line $i').join('\n');
        await mount(tester, body, width: 320);
        await tester.showKeyboard(_key('text'));
        await key(tester, LogicalKeyboardKey.keyG, modifier: modifier);
        await enter(tester, '150');
        await key(tester, LogicalKeyboardKey.numpadEnter);
        at(tester, body.lastIndexOf('line 149'));
        expect(
          tester.widget<TextField>(_key('text')).focusNode!.hasFocus,
          isTrue,
        );
        await key(tester, LogicalKeyboardKey.keyG, modifier: modifier);
        await enter(tester, '1');
        await key(tester, LogicalKeyboardKey.enter);
        at(tester, 0);
        unchanged(body);
      },
    );
  }

  testWidgets(
    'Esc and Back cancel without committing, exiting or clearing the selection',
    (tester) async {
      const body = 'one\ntwo\nthree';
      await mount(tester, body, dirty: true);
      const selected = TextSelection(baseOffset: 1, extentOffset: 5);
      buffer.text.selection = selected;
      for (final escape in [false, true]) {
        await tap(tester, 'lines');
        await enter(tester, '3');
        if (escape) {
          await key(tester, LogicalKeyboardKey.escape);
        } else {
          await tester.binding.handlePopRoute();
          await tester.pumpAndSettle();
        }
        expect(_key('line.input'), findsNothing);
        expect(find.text('保存修改？'), findsNothing);
        expect(buffer.text.selection, selected);
        unchanged(body, dirty: true);
      }
    },
  );

  testWidgets(
    'painted labels match real caret rows after wrapping, zoom, fold and expansion',
    (tester) async {
      const body = 'aa bb cc dd ee ff gg hh ii jj kk ll mm nn oo pp\nx\n\nlast';
      await mount(tester, body, width: 1280);
      final starts = [
        0,
        body.indexOf('x'),
        body.indexOf('\n\n') + 1,
        body.indexOf('last'),
      ];
      final initial = editor(tester);
      work.toggleEditorWrap(buffer);
      for (final (width, font) in [
        (1280, 13),
        (320, 13),
        (320, 20),
        (840, 20),
        (960, 16),
      ]) {
        tester.view.physicalSize = Size(width.toDouble(), 720);
        work.setEditorFont(buffer, font.toDouble());
        await tester.pumpAndSettle();
        expect(tester.takeException(), isNull);
        final ys = paintedRows(tester);
        expect(ys, hasLength(4));
        final render = editor(tester).renderEditable;
        double row(int offset) =>
            render.getLocalRectForCaret(TextPosition(offset: offset)).center.dy;
        for (var i = 1; i < starts.length; i++) {
          expect(ys[i] - ys.first, closeTo(row(starts[i]) - row(0), .51));
        }
        if (width == 320)
          expect(
            ys[1] - ys.first,
            greaterThan(render.preferredLineHeight * 1.5),
          );
        expect(editor(tester), same(initial));
        await jump(tester, 4);
        at(tester, starts.last);
        unchanged(body);
      }
    },
  );

  testWidgets(
    'short inset window still offers touch jump and number validation',
    (tester) async {
      const body = 'top\nmiddle\nend';
      await mount(tester, body, width: 320);
      tester.platformDispatcher.textScaleFactorTestValue = 1.6;
      tester.view.physicalSize = const Size(320, 400);
      tester.view.viewInsets = const FakeViewPadding(bottom: 304);
      await tester.pumpAndSettle();
      await tap(tester, 'lines');
      await enter(tester, '9');
      expect(tester.widget<IconButton>(_key('line.go')).onPressed, isNull);
      await enter(tester, '2');
      await tap(tester, 'line.go');
      at(tester, 4);
      unchanged(body);
    },
  );

  testWidgets(
    'a changing draft updates the valid range and changing buffers retires jump',
    (tester) async {
      await mount(tester, 'a\nb\nc');
      await tap(tester, 'lines');
      await enter(tester, '3');
      buffer.text.text = 'short';
      await tester.pumpAndSettle();
      expect(tester.widget<IconButton>(_key('line.go')).onPressed, isNull);
      expect(find.text('1 行  5 字符'), findsWidgets);
      await work.open('b.txt');
      await tester.pumpAndSettle();
      expect(tester.takeException(), isNull);
      expect(_key('line.input'), findsNothing);
      expect(work.current!.path, 'b.txt');
      expect(work.current!.text.selection.baseOffset, 4);
      expect(buffer.text.text, 'short');
      expect(files.writes, 0);
    },
  );

  testWidgets(
    'host input, find query and active composition do not lose Ctrl+G',
    (tester) async {
      final terminal = FocusNode();
      addTearDown(terminal.dispose);
      await mount(
        tester,
        'one\ntwo',
        width: 1280,
        surfaces: IdeSurfaces(
          terminal: (_, session) => TextField(focusNode: terminal),
        ),
      );
      await tap(tester, 'panel.terminal');
      terminal.requestFocus();
      await tester.pumpAndSettle();
      await key(
        tester,
        LogicalKeyboardKey.keyG,
        modifier: LogicalKeyboardKey.controlLeft,
      );
      expect(terminal.hasFocus, isTrue);
      expect(_key('line.input'), findsNothing);
      await tap(tester, 'panel.editor');
      await tap(tester, 'inFile');
      await key(
        tester,
        LogicalKeyboardKey.keyG,
        modifier: LogicalKeyboardKey.controlLeft,
      );
      expect(_key('inFile.query'), findsOneWidget);
      expect(_key('line.input'), findsNothing);
      await tap(tester, 'inFile.close');
      await tester.showKeyboard(_key('text'));
      buffer.text.value = const TextEditingValue(
        text: 'one\ntwo',
        selection: TextSelection.collapsed(offset: 3),
        composing: TextRange(start: 0, end: 3),
      );
      await key(
        tester,
        LogicalKeyboardKey.keyG,
        modifier: LogicalKeyboardKey.controlLeft,
      );
      expect(_key('line.input'), findsNothing);
      buffer.text.clearComposing();
      await key(
        tester,
        LogicalKeyboardKey.keyG,
        modifier: LogicalKeyboardKey.controlLeft,
      );
      expect(_key('line.input'), findsOneWidget);
      await tap(tester, 'line.close');
      unchanged('one\ntwo');
    },
  );

  testWidgets(
    'horizontal scrolling leaves the gutter pinned and a jump reveals column one',
    (tester) async {
      final body = 'wide ' * 100 + '\nsecond\nthird';
      await mount(tester, body, width: 320);
      final gutter = tester.getRect(_key('lines'));
      await tester.drag(_key('horizontal'), const Offset(-440, 0));
      await tester.pumpAndSettle();
      expect(tester.getRect(_key('lines')), gutter);
      await jump(tester, 2);
      at(tester, body.indexOf('second'));
      unchanged(body);
    },
  );
}

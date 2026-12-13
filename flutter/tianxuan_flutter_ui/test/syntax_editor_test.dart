import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:tianxuan_flutter_ui/tianxuan_flutter_ui.dart';

import 'support/memory_files.dart';

Finder _key(String name) => find.byKey(ValueKey('ide.' + name));
EditableTextState _editable(WidgetTester tester) => tester.state(
  find.descendant(of: _key('text'), matching: find.byType(EditableText)),
);

TextSpan _painted(WidgetTester tester) =>
    _editable(tester).renderEditable.text! as TextSpan;

Iterable<TextSpan> _runs(WidgetTester tester) =>
    _painted(tester).children?.whereType<TextSpan>() ?? const <TextSpan>[];

bool _has(WidgetTester tester, String lexeme, int argb) =>
    _runs(tester)
        .any((span) => span.text == lexeme && span.style?.color == Color(argb));

// Let a real background isolate run without advancing the fake debounce clock.
Future<void> _waitFor(WidgetTester tester, bool Function() ready) async {
  for (var attempt = 0; attempt < 100 && !ready(); attempt++) {
    await tester.runAsync(
      () => Future<void>.delayed(const Duration(milliseconds: 10)),
    );
    await tester.pump();
  }
  expect(
    ready(),
    isTrue,
    reason: 'Expected syntax was not rendered by the editor.',
  );
}

void _expectInputStayedOpen(WidgetTester tester) {
  expect(tester.testTextInput.hasAnyClients, isTrue);
  expect(
    tester.testTextInput.log.map((call) => call.method),
    isNot(
      contains(
        anyOf(
          'TextInput.setClient',
          'TextInput.clearClient',
          'TextInput.setEditingState',
        ),
      ),
    ),
  );
}

void main() {
  late WorkspaceController work;
  late MemoryFiles files;

  Future<void> mount(WidgetTester tester, String path, String body) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(1280, 640);
    files = MemoryFiles()..data[path] = body;
    work = WorkspaceController(project: 'synthetic', files: files);
    addTearDown(() {
      work.dispose();
      tester.view.resetDevicePixelRatio();
      tester.view.resetPhysicalSize();
    });
    await work.open(path);
    await tester.pumpWidget(MaterialApp(home: IdeShell(controller: work)));
    await tester.pump();
  }

  testWidgets('real light spans leave the original UTF-16 document intact', (
    tester,
  ) async {
    const body = 'fun sum(a: Int) = 1 // 示例\r\n"🧩"';
    await mount(tester, 'main.kt', body);
    final buffer = work.current!;
    final before = buffer.text.value;
    await _waitFor(tester, () => _has(tester, 'fun', 0xffcf222e));
    final root = _painted(tester);
    expect(root.style!.color, const Color(0xff24292f));
    expect(root.toPlainText(), body);
    expect(_has(tester, 'sum', 0xff8250df), isTrue);
    expect(_has(tester, 'Int', 0xff953800), isTrue);
    expect(_has(tester, '1', 0xff0550ae), isTrue);
    expect(_has(tester, '// 示例\r', 0xff6e7781), isTrue);
    expect(_has(tester, '"🧩"', 0xff0a3069), isTrue);
    final runs = _runs(tester);
    expect(
      runs.firstWhere((s) => s.text == 'fun').style!.fontWeight,
      FontWeight.w700,
    );
    expect(
      runs.firstWhere((s) => s.text == '// 示例\r').style!.fontStyle,
      FontStyle.italic,
    );
    expect(buffer.text.value, before);
    expect(buffer.dirty, isFalse);
    expect(files.reads, 1);
    expect(files.writes, 0);
  });

  testWidgets(
    'file extension selects JSON or Markdown and tabs stay isolated',
    (tester) async {
      const json = '{"answer": -1.0e2, "ok": true}';
      const md = '  # 文件\r\n> next\n+ item\n';
      await mount(tester, 'dir.v1/config.JsOn', json);
      final first = work.current!;
      await _waitFor(tester, () => _has(tester, '"answer"', 0xff953800));
      expect(
        _runs(tester).firstWhere((s) => s.text == '"answer"').style!.fontWeight,
        FontWeight.w500,
      );
      expect(_has(tester, '-1.0e2', 0xff0550ae), isTrue);
      files.data['read.Me.MarkDOWN'] = md;
      await work.open('read.Me.MarkDOWN');
      await tester.pump();
      await _waitFor(tester, () => _has(tester, '  # 文件\r', 0xffcf222e));
      expect(_has(tester, '> next', 0xff953800), isTrue);
      expect(_has(tester, '+ ', 0xffcf222e), isTrue);
      expect(_painted(tester).toPlainText(), md);
      work.select(first);
      await tester.pump();
      await _waitFor(tester, () => _has(tester, '"answer"', 0xff953800));
      expect(_painted(tester).toPlainText(), json);
      expect(work.current, same(first));
      expect(files.reads, 2);
      expect(files.writes, 0);
    },
  );

  testWidgets(
    'a settled recolor never writes through the text or input connection',
    (tester) async {
      await mount(tester, 'main.txt', 'if first');
      await _waitFor(tester, () => _has(tester, 'if', 0xffcf222e));
      await tester.showKeyboard(_key('text'));
      final buffer = work.current!;
      final editor = _editable(tester);
      final controller = buffer.text;
      const draft = TextEditingValue(
        text: 'return "🧩"\r\n42',
        selection: TextSelection(baseOffset: 6, extentOffset: 0),
      );
      tester.testTextInput.updateEditingValue(draft);
      await tester.pump();
      expect(controller.value, draft);
      tester.testTextInput.log.clear();
      var events = 0;
      controller.addListener(() => events++);
      await tester.pump(const Duration(milliseconds: 499));
      expect(_painted(tester).toPlainText(), draft.text);
      expect(_has(tester, 'return', 0xffcf222e), isFalse);
      await tester.pump(const Duration(milliseconds: 1));
      await _waitFor(tester, () => _has(tester, 'return', 0xffcf222e));
      expect(_editable(tester), same(editor));
      expect(editor.widget.controller, same(controller));
      expect(editor.widget.focusNode.hasFocus, isTrue);
      expect(controller.value, draft);
      expect(events, 0);
      _expectInputStayedOpen(tester);
      expect(buffer.dirty, isTrue);
      expect(buffer.savedText, 'if first');
      expect(files.writes, 0);
      expect(await work.save(buffer), isTrue);
      await tester.pump();
      expect(files.data['main.txt'], draft.text);
      expect(files.writes, 1);
      expect(controller.value, draft);
    },
  );

  testWidgets(
    'composition retains default underline until explicitly committed',
    (tester) async {
      await mount(tester, 'main.kt', 'if one');
      await _waitFor(tester, () => _has(tester, 'if', 0xffcf222e));
      await tester.showKeyboard(_key('text'));
      final buffer = work.current!;
      const draft = TextEditingValue(
        text: 'if 组合',
        selection: TextSelection.collapsed(offset: 5),
        composing: TextRange(start: 3, end: 5),
      );
      tester.testTextInput.updateEditingValue(draft);
      await tester.pump();
      tester.testTextInput.log.clear();
      await tester.pump(const Duration(seconds: 1));
      expect(_painted(tester).toPlainText(), draft.text);
      expect(_has(tester, 'if', 0xffcf222e), isFalse);
      expect(
        _runs(tester).singleWhere((s) => s.text == '组合').style!.decoration,
        TextDecoration.underline,
      );
      expect(buffer.text.value, draft);
      _expectInputStayedOpen(tester);
      final committed = draft.copyWith(composing: TextRange.empty);
      tester.testTextInput.updateEditingValue(committed);
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 499));
      expect(_has(tester, 'if', 0xffcf222e), isFalse);
      await tester.pump(const Duration(milliseconds: 1));
      await _waitFor(tester, () => _has(tester, 'if', 0xffcf222e));
      expect(buffer.text.value, committed);
      expect(files.writes, 0);
    },
  );

  testWidgets(
    'gutter, wrapping, search paint and zoom survive asynchronous color',
    (tester) async {
      const body =
          'return a_very_long_unbroken_identifier_abcdefghijklmnopqr\nif match(42)\n';
      await mount(tester, 'main.kt', body);
      final buffer = work.current!;
      final before = buffer.text.value;
      work.toggleEditorWrap(buffer);
      work.setEditorFont(buffer, 22);
      tester.view.physicalSize = const Size(320, 420);
      await tester.pump();
      await _waitFor(tester, () => _has(tester, 'match', 0xff8250df));
      expect(_painted(tester).style!.fontSize, 22);
      expect(_key('lines.paint'), findsOneWidget);
      await tester.tap(_key('inFile'));
      await tester.pumpAndSettle();
      await tester.enterText(_key('inFile.query'), 'match');
      await tester.pumpAndSettle();
      expect(
        _key('inFile.mark'),
        paints..rrect(color: const Color(0x4affc342)),
      );
      expect(_has(tester, 'match', 0xff8250df), isTrue);
      expect(buffer.text.value, before);
      expect(files.writes, 0);
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets('dense draft is plain and becomes colored again after editing', (
    tester,
  ) async {
    final body = '1 ' * 1025;
    await mount(tester, 'dense.txt', body);
    final buffer = work.current!;
    await tester.tap(_key('options'));
    await tester.pumpAndSettle();
    await _waitFor(tester, () => find.text('纯文本：着色区间过多').evaluate().isNotEmpty);
    expect(_painted(tester).toPlainText(), body);
    expect(_runs(tester), isEmpty);
    expect(buffer.dirty, isFalse);
    await tester.binding.handlePopRoute();
    await tester.pumpAndSettle();
    buffer.text.value = const TextEditingValue(
      text: 'return 1',
      selection: TextSelection.collapsed(offset: 1),
    );
    await tester.pump(const Duration(milliseconds: 500));
    await _waitFor(tester, () => _has(tester, 'return', 0xffcf222e));
    expect(_painted(tester).toPlainText(), 'return 1');
    expect(buffer.text.selection.extentOffset, 1);
    expect(files.writes, 0);
  });
}

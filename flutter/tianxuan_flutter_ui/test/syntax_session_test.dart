import 'dart:async';

import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:tianxuan_flutter_ui/src/syntax_editing.dart';
import 'package:tianxuan_flutter_ui/src/syntax_lexer.dart';

class _Call {
  _Call(this.text, this.extension);
  final String text;
  final String extension;
  final done = Completer<SyntaxHighlight?>();

  void succeed() =>
      done.complete(SyntaxHighlight(text, extension, isDark: false));
}

class _Gate {
  final issued = <_Call>[];
  Future<SyntaxHighlight?> call(String text, String ext) {
    final request = _Call(text, ext);
    issued.add(request);
    return request.done.future;
  }
}

Future<void> _ms(WidgetTester tester, int milliseconds) =>
    tester.pump(Duration(milliseconds: milliseconds));

void main() {
  late _Gate gate;
  late SyntaxSession session;
  late SyntaxEditingController editor;

  void start(String text, {String path = 'main.kt'}) {
    gate = _Gate();
    session = SyntaxSession(worker: gate.call);
    editor = SyntaxEditingController(path)..text = text;
    addTearDown(() {
      session.dispose();
      editor.dispose();
    });
    session.follow(editor);
  }

  TextSpan project(WidgetTester tester, {double size = 13}) =>
      editor.buildTextSpan(
        context: tester.element(find.byType(SizedBox)),
        style: TextStyle(fontSize: size),
        withComposing: true,
      );

  testWidgets(
    'first nonempty input starts immediately; selection alone does not reset 500 ms',
    (tester) async {
      start('', path: 'folder.v1/file.JsOn');
      expect(gate.issued, isEmpty);
      expect(editor.status.value, SyntaxStatus.plain);
      editor.text = 'true';
      expect(gate.issued.single.extension, 'JsOn');
      gate.issued.single.succeed();
      await tester.pump();
      expect(editor.status.value, SyntaxStatus.colored);
      editor.text = 'false';
      await _ms(tester, 250);
      editor.selection = const TextSelection.collapsed(offset: 2);
      await _ms(tester, 249);
      expect(gate.issued, hasLength(1));
      expect(editor.status.value, SyntaxStatus.waiting);
      await _ms(tester, 1);
      expect(gate.issued, hasLength(2));
      expect(gate.issued.last.text, 'false');
      gate.issued.last.succeed();
      await tester.pump();
      editor.selection = const TextSelection(baseOffset: 4, extentOffset: 1);
      await _ms(tester, 1500);
      expect(gate.issued, hasLength(2));
      expect(editor.status.value, SyntaxStatus.colored);
    },
  );

  testWidgets(
    'each text edit restarts debounce; opening the same controller does not',
    (tester) async {
      start('return 0');
      gate.issued.single.succeed();
      await tester.pump();
      for (var i = 1; i <= 10; i++) {
        editor.text = 'return $i';
        session.follow(editor);
        await _ms(tester, 499);
        expect(gate.issued, hasLength(1));
      }
      await _ms(tester, 1);
      expect(gate.issued.last.text, 'return 10');
      gate.issued.last.succeed();
      await tester.pump();
      editor.clear();
      await _ms(tester, 600);
      expect(gate.issued, hasLength(2));
      expect(editor.status.value, SyntaxStatus.plain);
      editor.text = 'return 11';
      await _ms(tester, 499);
      expect(gate.issued, hasLength(2));
      await _ms(tester, 1);
      expect(gate.issued, hasLength(3));
      gate.issued.last.succeed();
      await tester.pump();
    },
  );

  testWidgets(
    'A to B to A cannot publish the first equal source; queued B is replaced',
    (tester) async {
      start('if one');
      final history = <SyntaxStatus>[];
      editor.status.addListener(() => history.add(editor.status.value));
      editor.text = 'if two';
      await _ms(tester, 500);
      editor.text = 'if one';
      await _ms(tester, 500);
      expect(gate.issued, hasLength(1));
      gate.issued.first.succeed();
      await tester.pump();
      expect(gate.issued.map((c) => c.text), ['if one', 'if one']);
      expect(history, isEmpty);
      expect(editor.status.value, SyntaxStatus.waiting);
      gate.issued.last.succeed();
      await tester.pump();
      expect(history, [SyntaxStatus.colored]);
    },
  );

  testWidgets(
    'new edit invalidates an already queued pass even before its own deadline',
    (tester) async {
      start('if one');
      editor.text = 'if two';
      await _ms(tester, 500);
      editor.text = 'if tri';
      await _ms(tester, 100);
      gate.issued.first.succeed();
      await tester.pump();
      expect(gate.issued, hasLength(1));
      await _ms(tester, 399);
      expect(gate.issued, hasLength(1));
      await _ms(tester, 1);
      expect(gate.issued.last.text, 'if tri');
      gate.issued.last.succeed();
      await tester.pump();
      expect(editor.status.value, SyntaxStatus.colored);
    },
  );

  testWidgets(
    'same path and content but different controller reject stale results and errors',
    (tester) async {
      start('if ready');
      final other = SyntaxEditingController('main.kt')..text = editor.text;
      addTearDown(other.dispose);
      session.follow(other);
      expect(editor.status.value, SyntaxStatus.plain);
      gate.issued.single.succeed();
      await tester.pump();
      expect(other.status.value, SyntaxStatus.waiting);
      expect(gate.issued, hasLength(2));
      session.follow(editor);
      gate.issued.last.done.completeError(StateError('stale'));
      await tester.pump();
      expect(other.status.value, SyntaxStatus.plain);
      expect(editor.status.value, SyntaxStatus.waiting);
      gate.issued.last.succeed();
      await tester.pump();
      expect(editor.status.value, SyntaxStatus.colored);
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets(
    'composition rejects outstanding syntax and never invokes a worker while active',
    (tester) async {
      start('if 输入');
      editor.value = editor.value.copyWith(
        composing: const TextRange(start: 3, end: 5),
        selection: const TextSelection.collapsed(offset: 5),
      );
      gate.issued.single.succeed();
      await _ms(tester, 1500);
      expect(editor.status.value, SyntaxStatus.composing);
      expect(editor.value.composing, const TextRange(start: 3, end: 5));
      expect(gate.issued, hasLength(1));
      editor.value = editor.value.copyWith(text: 'if 组合');
      await _ms(tester, 1500);
      expect(gate.issued, hasLength(1));
      editor.clearComposing();
      await _ms(tester, 499);
      expect(gate.issued, hasLength(1));
      await _ms(tester, 1);
      expect(gate.issued.last.text, 'if 组合');
      gate.issued.last.succeed();
      await tester.pump();
      expect(editor.status.value, SyntaxStatus.colored);
      expect(editor.selection.extentOffset, 5);
    },
  );

  testWidgets(
    'oversized snapshots bypass all workers and clear a stale projection',
    (tester) async {
      await tester.pumpWidget(const SizedBox());
      start('if ' + '🧩' * 255998 + ' ');
      expect(editor.text.length, 512000);
      expect(gate.issued, hasLength(1));
      gate.issued.single.succeed();
      await tester.pump();
      expect(editor.status.value, SyntaxStatus.colored);
      expect(project(tester).toPlainText(), editor.text);
      editor.text = editor.text + '!';
      expect(editor.text.length, 512001);
      expect(editor.status.value, SyntaxStatus.long);
      await _ms(tester, 1000);
      expect(gate.issued, hasLength(1));
      expect(project(tester).children, isNull);
      expect(project(tester).text, same(editor.text));
      editor.text = '1 ' * (2 * 1024 * 1024);
      await _ms(tester, 1000);
      expect(gate.issued, hasLength(1));
      expect(project(tester).text, same(editor.text));
      editor.text = 'fun ok()';
      await _ms(tester, 500);
      gate.issued.last.succeed();
      await tester.pump();
      expect(editor.status.value, SyntaxStatus.colored);
    },
  );

  testWidgets(
    '1,024 overlays give at most 2,049 children; 1,025 cannot partially color',
    (tester) async {
      await tester.pumpWidget(const SizedBox());
      start(' ' + '1 ' * 1024);
      gate.issued.single.succeed();
      await tester.pump();
      expect(SyntaxSession.maxOverlays, 1024);
      final colored = project(tester);
      expect(colored.toPlainText(), editor.text);
      expect(colored.children, hasLength(2049));
      editor.selection = const TextSelection.collapsed(offset: 2);
      expect(project(tester, size: 22).children, same(colored.children));
      expect(project(tester, size: 22).style!.fontSize, 22);
      expect(gate.issued, hasLength(1));
      editor.text = ' ' + '1 ' * 1025;
      expect(project(tester).children, isNull);
      await _ms(tester, 500);
      gate.issued.last.succeed();
      await tester.pump();
      expect(editor.status.value, SyntaxStatus.dense);
      expect(project(tester).text, same(editor.text));
      expect(project(tester).children, isNull);
    },
  );

  testWidgets(
    'wrong body, dark result, worker failure and no tokens degrade without exposing text',
    (tester) async {
      await tester.pumpWidget(const SizedBox());
      start('if one');
      gate.issued.single.done.complete(
        SyntaxHighlight('if two', 'kt', isDark: false),
      );
      await tester.pump();
      expect(editor.status.value, SyntaxStatus.unavailable);
      expect(project(tester).text, 'if one');
      editor.text = 'if dark';
      await _ms(tester, 500);
      gate.issued.last.done.complete(SyntaxHighlight(editor.text, 'kt'));
      await tester.pump();
      expect(editor.status.value, SyntaxStatus.unavailable);
      editor.text = 'if failure';
      await _ms(tester, 500);
      gate.issued.last.done.completeError(
        StateError('never display this message'),
      );
      await tester.pump();
      expect(editor.status.value, SyntaxStatus.unavailable);
      expect(editor.status.value.label, isNot(contains('never display')));
      expect(project(tester).text, 'if failure');
      editor.text = 'neutral';
      await _ms(tester, 500);
      gate.issued.last.succeed();
      await tester.pump();
      expect(editor.status.value, SyntaxStatus.plain);
      expect(project(tester).children, isNull);
      editor.text = 'return';
      await _ms(tester, 500);
      gate.issued.last.succeed();
      await tester.pump();
      expect(editor.status.value, SyntaxStatus.colored);
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets(
    'dispose cancels timers and late replies cannot notify an old editor',
    (tester) async {
      start('if old');
      editor.text = 'if new';
      await _ms(tester, 499);
      session.dispose();
      final snapshot = editor.value;
      gate.issued.single.succeed();
      await _ms(tester, 1500);
      expect(gate.issued, hasLength(1));
      expect(editor.status.value, SyntaxStatus.plain);
      expect(editor.value, snapshot);
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets('closing an in-flight buffer before changing focus is safe', (
    tester,
  ) async {
    start('if survivor');
    gate.issued.single.succeed();
    await tester.pump();
    final temporary = SyntaxEditingController('closed.json')
      ..text = '{"key":0}';
    session.follow(temporary);
    temporary.dispose();
    session.follow(editor);
    gate.issued.last.succeed();
    await tester.pump();
    expect(gate.issued, hasLength(3));
    expect(editor.status.value, SyntaxStatus.waiting);
    gate.issued.last.succeed();
    await tester.pump();
    expect(editor.status.value, SyntaxStatus.colored);
    expect(tester.takeException(), isNull);
  });
}

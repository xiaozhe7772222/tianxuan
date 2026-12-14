import 'dart:async';

import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:tianxuan_flutter_ui/src/syntax_editing.dart';
import 'package:tianxuan_flutter_ui/src/syntax_lexer.dart';

class _Worker {
  final inputs = <String>[];
  final results = <Completer<SyntaxHighlight?>>[];

  Future<SyntaxHighlight?> run(String source, String extension) {
    inputs.add(source);
    final done = Completer<SyntaxHighlight?>();
    results.add(done);
    return done.future;
  }

  void succeed(int i) {
    results[i].complete(SyntaxHighlight(inputs[i], 'kt', isDark: false));
  }
}

void main() {
  late _Worker oldWorker;
  late _Worker newWorker;
  late SyntaxSession first;
  late SyntaxSession second;
  late SyntaxEditingController editor;

  void start() {
    oldWorker = _Worker();
    newWorker = _Worker();
    first = SyntaxSession(worker: oldWorker.run);
    second = SyntaxSession(worker: newWorker.run);
    editor = SyntaxEditingController('draft.kt')..text = 'return 1';
    addTearDown(() {
      first.dispose();
      second.dispose();
      editor.dispose();
    });
    first.follow(editor);
  }

  testWidgets(
    'a handoff cancels the retired 500 ms timer, not the new editor debounce',
    (tester) async {
      start();
      oldWorker.succeed(0);
      await tester.pump();
      editor.text = 'return 2';
      await tester.pump(const Duration(milliseconds: 499));
      second.follow(editor);
      expect(newWorker.inputs, ['return 2']);
      newWorker.succeed(0);
      await tester.pump(const Duration(milliseconds: 1));
      expect(oldWorker.inputs, ['return 1']);
      expect(editor.status.value, SyntaxStatus.colored);
      editor.text = 'return 3';
      await tester.pump(const Duration(milliseconds: 499));
      expect(newWorker.inputs, ['return 2']);
      await tester.pump(const Duration(milliseconds: 1));
      expect(newWorker.inputs, ['return 2', 'return 3']);
      expect(oldWorker.inputs, ['return 1']);
      newWorker.succeed(1);
      await tester.pump();
      expect(editor.status.value, SyntaxStatus.colored);
    },
  );

  testWidgets(
    'a queued old snapshot is not started after ownership transfers',
    (tester) async {
      start();
      editor.text = 'return 2';
      await tester.pump(const Duration(milliseconds: 500));
      expect(oldWorker.inputs, ['return 1']);
      second.follow(editor);
      expect(newWorker.inputs, ['return 2']);
      oldWorker.succeed(0);
      await tester.pump();
      expect(oldWorker.inputs, ['return 1']);
      expect(editor.status.value, SyntaxStatus.waiting);
      newWorker.succeed(0);
      await tester.pump();
      expect(editor.status.value, SyntaxStatus.colored);
    },
  );

  for (final success in [false, true]) {
    final kind = success ? 'successful completion' : 'worker error';
    testWidgets('an old $kind cannot override the new plain-text fallback', (
      tester,
    ) async {
      start();
      second.follow(editor);
      newWorker.results.single.complete(null);
      await tester.pump();
      expect(editor.status.value, SyntaxStatus.dense);
      if (success) {
        oldWorker.succeed(0);
      } else {
        oldWorker.results.single.completeError(StateError('obsolete'));
      }
      await tester.pump();
      expect(editor.status.value, SyntaxStatus.dense);
      expect(editor.text, 'return 1');
      expect(tester.takeException(), isNull);
    });
  }

  testWidgets(
    'the new owner preserves composition and selection without re-emitting input',
    (tester) async {
      start();
      const composing = TextEditingValue(
        text: 'return 输入',
        selection: TextSelection.collapsed(offset: 9),
        composing: TextRange(start: 7, end: 9),
      );
      editor.value = composing;
      var inputEvents = 0;
      editor.addListener(() => inputEvents++);
      second.follow(editor);
      first.dispose();
      oldWorker.succeed(0);
      await tester.pump(const Duration(milliseconds: 600));
      expect(editor.status.value, SyntaxStatus.composing);
      expect(editor.value, composing);
      expect(newWorker.inputs, isEmpty);
      expect(inputEvents, 0);
      final committed = composing.copyWith(composing: TextRange.empty);
      editor.value = committed;
      await tester.pump(const Duration(milliseconds: 500));
      expect(newWorker.inputs, [composing.text]);
      newWorker.succeed(0);
      await tester.pump();
      expect(editor.status.value, SyntaxStatus.colored);
      expect(editor.value, committed);
      expect(inputEvents, 1);
    },
  );

  testWidgets(
    'only the active owner clears its projection and the editor stays reusable',
    (tester) async {
      start();
      oldWorker.succeed(0);
      await tester.pump();
      final history = <SyntaxStatus>[];
      editor.status.addListener(() => history.add(editor.status.value));
      second.follow(editor);
      expect(history, [SyntaxStatus.waiting]);
      first.dispose();
      newWorker.succeed(0);
      await tester.pump();
      expect(history, [SyntaxStatus.waiting, SyntaxStatus.colored]);
      second.dispose();
      second.dispose();
      expect(history, [
        SyntaxStatus.waiting,
        SyntaxStatus.colored,
        SyntaxStatus.plain,
      ]);
      final replacement = SyntaxSession(worker: newWorker.run);
      addTearDown(replacement.dispose);
      replacement.follow(editor);
      newWorker.succeed(1);
      await tester.pump();
      expect(editor.status.value, SyntaxStatus.colored);
      expect(editor.text, 'return 1');
    },
  );
}

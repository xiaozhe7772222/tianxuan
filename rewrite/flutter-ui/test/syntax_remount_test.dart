import 'dart:async';

import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:tianxuan_flutter_ui/src/syntax_editing.dart';
import 'package:tianxuan_flutter_ui/src/syntax_lexer.dart';
import 'package:tianxuan_flutter_ui/tianxuan_flutter_ui.dart';

import 'support/memory_files.dart';

void main() {
  for (final wrap in [true, false]) {
    final name = wrap ? 'a new host wrapper' : 'a fresh shell key';
    testWidgets(
      '$name can remount the same active document without setting state during teardown',
      (tester) async {
        final files = MemoryFiles();
        final work = WorkspaceController(project: 'desk', files: files);
        addTearDown(work.dispose);
        await work.open('a.txt');
        final draft = work.current!;
        draft.text.value = const TextEditingValue(
          text: 'return 7',
          selection: TextSelection(baseOffset: 0, extentOffset: 6),
        );
        final before = draft.text.value;
        await tester.pumpWidget(MaterialApp(home: IdeShell(controller: work)));
        await tester.pumpAndSettle();
        expect(tester.takeException(), isNull);
        final replacement = wrap
            ? PopScope<Object?>(
                canPop: false,
                child: IdeShell(controller: work),
              )
            : IdeShell(key: const ValueKey('other layout'), controller: work);
        await tester.pumpWidget(MaterialApp(home: replacement));
        await tester.pumpAndSettle();
        expect(tester.takeException(), isNull);
        expect(work.current, same(draft));
        expect(draft.text.value, before);
        expect(draft.dirty, isTrue);
        expect(files.reads, 1);
        expect(files.writes, 0);
        expect(
          tester
              .widget<TextField>(find.byKey(const ValueKey('ide.text')))
              .controller,
          same(draft.text),
        );
      },
    );
  }

  for (final release in [true, false]) {
    final name = release
        ? 'disposing the retired session'
        : 'a late reply from the retired session';
    testWidgets('$name cannot reset an editor adopted by the new session', (
      tester,
    ) async {
      final editor = SyntaxEditingController('example.kt')..text = 'return 7';
      final before = editor.value;
      final oldDone = Completer<SyntaxHighlight?>();
      final freshDone = Completer<SyntaxHighlight?>();
      final retired = SyntaxSession(worker: (_, _) => oldDone.future);
      final active = SyntaxSession(worker: (_, _) => freshDone.future);
      addTearDown(() {
        retired.dispose();
        active.dispose();
        editor.dispose();
      });
      retired.follow(editor);
      active.follow(editor);
      freshDone.complete(SyntaxHighlight(editor.text, 'kt', isDark: false));
      await tester.pump();
      expect(editor.status.value, SyntaxStatus.colored);
      if (release) retired.dispose();
      oldDone.complete(null);
      await tester.pump();
      expect(editor.status.value, SyntaxStatus.colored);
      expect(editor.value, before);
      expect(tester.takeException(), isNull);
    });
  }
}

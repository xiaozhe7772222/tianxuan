import 'dart:async';

import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:tianxuan_flutter_ui/src/syntax_editing.dart';
import 'package:tianxuan_flutter_ui/tianxuan_flutter_ui.dart';

import 'support/memory_files.dart';

void main() {
  test('only a file suffix can reach the worker, including dotfiles', () {
    for (final (path, suffix) in [
      ('dir.json/file', ''),
      ('dir.v1/name.kt', 'kt'),
      ('.env', 'env'),
      ('a.b.c', 'c'),
      ('no_extension', ''),
      ('trailing.', ''),
    ]) {
      final controller = SyntaxEditingController(path);
      expect(controller.extension, suffix);
      controller.dispose();
    }
  });

  test('actual background isolate applies the overlay and length limits independently', () async {
    final session = SyntaxSession();
    addTearDown(session.dispose);
    for (final (text, status) in [
      ('1 ' * 1024, SyntaxStatus.colored),
      ('1 ' * 1025, SyntaxStatus.dense),
      ('1 ' * 256000, SyntaxStatus.dense),
      ('\n' * 512000, SyntaxStatus.plain),
      ('if ' + '🧩' * 255998 + ' ', SyntaxStatus.colored),
      ('if ' + '🧩' * 255999, SyntaxStatus.long),
    ]) {
      final editor = SyntaxEditingController('a.kt')..text = text;
      final before = editor.value;
      final done = Completer<SyntaxStatus>();
      editor.status.addListener(() {
        if (!done.isCompleted && editor.status.value != SyntaxStatus.waiting) {
          done.complete(editor.status.value);
        }
      });
      try {
        session.follow(editor);
        expect(await done.future.timeout(const Duration(seconds: 15)), status);
        expect(editor.value, before);
        expect(editor.text, same(text));
      } finally {
        session.follow(null);
        editor.dispose();
      }
    }
  });

  testWidgets(
    'the small editor menu exposes plain-mode status without changing the draft',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(320, 400);
      tester.view.viewInsets = const FakeViewPadding(bottom: 304);
      tester.platformDispatcher.textScaleFactorTestValue = 1.6;
      final body = '1 ' * 1025;
      final files = MemoryFiles()..data['a.txt'] = body;
      final work = WorkspaceController(project: 'synthetic', files: files);
      addTearDown(() {
        work.dispose();
        tester.view.resetDevicePixelRatio();
        tester.view.resetPhysicalSize();
        tester.view.resetViewInsets();
        tester.platformDispatcher.clearTextScaleFactorTestValue();
      });
      await work.open('a.txt');
      final before = work.current!.text.value;
      await tester.pumpWidget(MaterialApp(home: IdeShell(controller: work)));
      final code = work.current!.text as SyntaxEditingController;
      for (
        var i = 0;
        i < 100 && code.status.value == SyntaxStatus.waiting;
        i++
      ) {
        await tester.runAsync(
          () => Future<void>.delayed(const Duration(milliseconds: 10)),
        );
        await tester.pump();
      }
      expect(code.status.value, SyntaxStatus.dense);
      final field = tester.state<EditableTextState>(find.byType(EditableText));
      final root = field.renderEditable.text! as TextSpan;
      expect(root.children, isNull);
      expect(root.toPlainText(), body);
      expect(root.style!.color, const Color(0xff24292f));
      await tester.tap(find.byKey(const ValueKey('ide.options')));
      await tester.pumpAndSettle();
      final label = find.text('纯文本：着色区间过多');
      expect(label, findsOneWidget);
      await tester.ensureVisible(label);
      await tester.pumpAndSettle();
      expect(label.hitTestable(), findsOneWidget);
      expect(tester.takeException(), isNull);
      await tester.binding.handlePopRoute();
      await tester.pumpAndSettle();
      expect(work.current!.text.value, before);
      expect(files.writes, 0);
    },
  );
}

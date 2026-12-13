import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:tianxuan_flutter_ui/tianxuan_flutter_ui.dart';

import 'support/memory_files.dart';

void main() {
  late WorkspaceController work;
  late MemoryFiles files;

  Future<void> mount(WidgetTester tester, String text) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(1280, 600);
    files = MemoryFiles()..data['a.txt'] = text;
    work = WorkspaceController(project: 'coordinates', files: files);
    addTearDown(() {
      work.dispose();
      tester.view.resetDevicePixelRatio();
      tester.view.resetPhysicalSize();
    });
    await work.open('a.txt');
    await tester.pumpWidget(MaterialApp(home: IdeShell(controller: work)));
    await tester.pumpAndSettle();
  }

  for (final (label, text, line, column) in [
    ('standalone CR', 'a\rb', 1, 3),
    ('LF', 'a\nb', 2, 1),
    ('CRLF', 'a\r\nb', 2, 1),
    ('mixed endings and a final LF', '\r\r\n\nx\rb\n', 3, 3),
  ]) {
    testWidgets(
      'UI-15a: $label uses the same row for search and the painted editor',
      (tester) async {
        await mount(tester, text);
        final render = tester
            .state<EditableTextState>(find.byType(EditableText))
            .renderEditable;
        final start = text.indexOf('b');
        double y(int offset) =>
            render.getLocalRectForCaret(TextPosition(offset: offset)).center.dy;
        expect(
          y(start) - y(0),
          closeTo((line - 1) * render.preferredLineHeight, .5),
        );
        await tester.tap(find.byKey(const ValueKey('ide.inFile')));
        await tester.pumpAndSettle();
        await tester.enterText(
          find.byKey(const ValueKey('ide.inFile.query')),
          'b',
        );
        await tester.pumpAndSettle();
        expect(find.text('行 $line · 列 $column'), findsOneWidget);
        expect(
          find.bySemanticsLabel('第 1 处，共 1 处，第 $line 行，第 $column 列'),
          findsOneWidget,
        );
        await tester.tap(find.byKey(const ValueKey('ide.inFile.close')));
        await tester.pumpAndSettle();
        expect(
          work.current!.text.selection,
          TextSelection(baseOffset: start, extentOffset: start + 1),
        );
        expect(work.current!.text.text, text);
        expect(work.hasUnsaved, isFalse);
        expect(files.writes, 0);
      },
    );
  }

  testWidgets('empty draft and final blank lines retain a real caret row', (
    tester,
  ) async {
    await mount(tester, '');
    for (final (text, rows) in [
      ('', 1),
      ('\r', 1),
      ('\n', 2),
      ('\r\n', 2),
      ('x\n\n', 3),
    ]) {
      work.current!.text.text = text;
      await tester.pumpAndSettle();
      final render = tester
          .state<EditableTextState>(find.byType(EditableText))
          .renderEditable;
      final first = render.getLocalRectForCaret(const TextPosition(offset: 0));
      final last = render.getLocalRectForCaret(
        TextPosition(offset: text.length),
      );
      expect(
        last.center.dy - first.center.dy,
        closeTo((rows - 1) * render.preferredLineHeight, .5),
      );
    }
    expect(files.writes, 0);
    expect(tester.takeException(), isNull);
  });
}

import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:tianxuan_flutter_ui/tianxuan_flutter_ui.dart';

import 'support/memory_files.dart';

Finder _key(String name) => find.byKey(ValueKey('ide.inFile' + name));

void main() {
  late MemoryFiles files;
  late WorkspaceController work;
  late TextEditingController query;

  Future<void> mount(WidgetTester tester) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(1280, 640);
    files = MemoryFiles()..data['a.txt'] = 'line 1\r\n🧩 target\nfinal';
    work = WorkspaceController(project: 'find', files: files);
    addTearDown(() {
      work.dispose();
      tester.view.resetDevicePixelRatio();
      tester.view.resetPhysicalSize();
    });
    await work.open('a.txt');
    await tester.pumpWidget(MaterialApp(home: IdeShell(controller: work)));
    await tester.pumpAndSettle();
    await tester.tap(_key(''));
    await tester.pumpAndSettle();
    query = tester.widget<TextField>(_key('.query')).controller!;
  }

  testWidgets(
    'the visible mark follows the text boxes without rewriting the selection',
    (tester) async {
      await mount(tester);
      final editor = work.current!.text;
      final before = editor.value;
      query.text = 'target';
      await tester.pumpAndSettle();
      expect(find.text('行 2 · 列 4'), findsOneWidget);
      expect(_key('.mark'), paints..rrect(color: const Color(0x4affc342)));
      expect(editor.value, before);
      query.text = 'missing';
      await tester.pumpAndSettle();
      expect(find.text('未找到'), findsOneWidget);
      expect(
        _key('.mark'),
        isNot(paints..rrect(color: const Color(0x4affc342))),
      );
      expect(editor.value, before);
      expect(files.writes, 0);
    },
  );

  testWidgets(
    'a superseded multi-batch search cannot publish on a new draft or query',
    (tester) async {
      await mount(tester);
      final editor = work.current!.text;
      // Update again before the next event loop turn. Only the final short
      // draft reaches layout, while the first two scans have started.
      editor.text = 'a' * 131072;
      query.text = 'a';
      query.text = 'b';
      editor.text = 'last b only';
      await tester.pumpAndSettle();
      expect(find.text('1/1'), findsOneWidget);
      expect(find.text('行 1 · 列 6'), findsOneWidget);
      expect(files.writes, 0);
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets(
    'switching buffers cancels pending work before it can move another caret',
    (tester) async {
      await mount(tester);
      final a = work.current!;
      await work.open('b.txt');
      final b = work.current!;
      final previous = b.text.value;
      work.select(a);
      await tester.pumpAndSettle();
      await tester.tap(_key(''));
      await tester.pumpAndSettle();
      query = tester.widget<TextField>(_key('.query')).controller!;
      a.text.text = 'a' * 131072;
      query.text = 'a';
      work.select(b);
      await tester.pumpAndSettle();
      expect(_key('.query'), findsNothing);
      expect(b.text.value, previous);
      expect(files.reads, 2);
      expect(files.writes, 0);
      expect(tester.takeException(), isNull);
    },
  );
}

import 'package:flutter/services.dart' show MethodCall, SystemChannels;
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:tianxuan_flutter_ui/tianxuan_flutter_ui.dart';

import 'support/memory_files.dart';

Finder _key(String name) => find.byKey(ValueKey('ide.' + name));
Finder _item(String name) => name == 'copy' ? find.text('复制全文') : _key(name);

void main() {
  late WorkspaceController work;
  late MemoryFiles files;
  late EditorBuffer a;
  late EditorBuffer b;
  late List<MethodCall> clipboard;

  Future<void> mount(WidgetTester tester) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(960, 720);
    clipboard = [];
    final messenger = tester.binding.defaultBinaryMessenger;
    // Capture the entire platform channel in-process. No forwarding.
    messenger.setMockMethodCallHandler(SystemChannels.platform, (call) async {
      if (call.method.startsWith('Clipboard.')) clipboard.add(call);
      return null;
    });
    files = MemoryFiles();
    work = WorkspaceController(project: 'same', files: files);
    addTearDown(() {
      messenger.setMockMethodCallHandler(SystemChannels.platform, null);
      work.dispose();
      tester.view.resetDevicePixelRatio();
      tester.view.resetPhysicalSize();
    });
    await work.open('a.txt');
    a = work.current!..text.text = 'draft A';
    work.setEditorFont(a, 16);
    await work.open('b.txt');
    b = work.current!..text.text = 'draft B';
    work.setEditorFont(b, 18);
    work.select(a);
    await tester.pumpWidget(MaterialApp(home: IdeShell(controller: work)));
    await tester.pumpAndSettle();
    await tester.tap(_key('options'));
    await tester.pumpAndSettle();
    expect(_key('wrap').hitTestable(), findsOneWidget);
    clipboard.clear();
  }

  void unchanged(WidgetTester tester) {
    expect(a.wrap, isFalse);
    expect(b.wrap, isFalse);
    expect(a.font, 16);
    expect(b.font, 18);
    expect(a.text.text, 'draft A');
    expect(b.text.text, 'draft B');
    expect(_key('line.input'), findsNothing);
    expect(
      clipboard.where((call) => call.method == 'Clipboard.setData'),
      isEmpty,
    );
    expect(files.reads, 2);
    expect(files.writes, 0);
    expect(tester.takeException(), isNull);
  }

  for (final action in [
    'wrap',
    'larger',
    'smaller',
    'resetSize',
    'line.menu',
    'copy',
  ]) {
    testWidgets(
      'display menu opened on A cannot redirect $action to B after rebuild',
      (tester) async {
        await mount(tester);
        final target = _item(action);
        expect(target.hitTestable(), findsOneWidget);
        work.select(b);
        await tester.pumpAndSettle();
        if (target.evaluate().isNotEmpty) {
          await tester.tap(target);
          await tester.pumpAndSettle();
        }
        expect(work.current, same(b));
        unchanged(tester);
      },
    );
  }

  testWidgets(
    'a visible stale tap before repaint cannot change the old tab either',
    (tester) async {
      await mount(tester);
      work.select(b);
      await tester.tap(_key('wrap'));
      await tester.pumpAndSettle();
      expect(work.current, same(b));
      unchanged(tester);
    },
  );

  testWidgets(
    'A to B to A invalidates the original choice even before the next frame',
    (tester) async {
      await mount(tester);
      work.select(b);
      work.select(a);
      await tester.tap(_key('larger'));
      await tester.pumpAndSettle();
      expect(work.current, same(a));
      unchanged(tester);
    },
  );

  testWidgets('same-name project replacement leaves no orphaned display menu', (
    tester,
  ) async {
    await mount(tester);
    final otherFiles = MemoryFiles();
    final other = WorkspaceController(project: work.project, files: otherFiles);
    addTearDown(other.dispose);
    await other.open(a.path);
    other.current!.text.text = 'other project';
    await tester.pumpWidget(MaterialApp(home: IdeShell(controller: other)));
    await tester.pumpAndSettle();
    expect(
      find.byKey(const ValueKey('ide.wrap'), skipOffstage: false),
      findsNothing,
    );
    expect(other.current!.text.text, 'other project');
    expect(other.current!.wrap, isFalse);
    expect(otherFiles.writes, 0);
    unchanged(tester);
  });
}

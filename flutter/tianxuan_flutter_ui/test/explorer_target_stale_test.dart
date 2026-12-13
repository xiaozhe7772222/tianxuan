import 'dart:async';

import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:tianxuan_flutter_ui/tianxuan_flutter_ui.dart';

import 'support/memory_files.dart';

Finder _key(String name) => find.byKey(ValueKey('ide.' + name));

class _Tree implements WorkspaceFiles {
  final files = MemoryFiles()..data['src/a.txt'] = 'unlisted synthetic decoy';
  final opened = <String>[];
  final listed = <String>[];
  final pending = Completer<DirectorySnapshot>();
  final root = DirectorySnapshot(const [
    WorkspaceEntry('src', isDirectory: true),
    WorkspaceEntry('a.txt'),
    WorkspaceEntry('b.txt'),
  ]);
  final src = DirectorySnapshot(const [WorkspaceEntry('main.dart')]);
  bool hold = false;
  bool replace = false;

  @override
  Future<DirectorySnapshot> list(String project, String directory) async {
    listed.add(directory);
    if (hold) return pending.future;
    if (directory.isEmpty)
      return replace
          ? DirectorySnapshot(const [WorkspaceEntry('b.txt')])
          : root;
    return src;
  }

  @override
  Future<WorkspaceDocument> open(String project, String relativePath) {
    opened.add(relativePath);
    return files.open(project, relativePath);
  }
}

void main() {
  late _Tree tree;
  late WorkspaceController work;

  Future<void> mount(WidgetTester tester) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(1080, 720);
    tree = _Tree();
    work = WorkspaceController(project: 'same', files: tree);
    addTearDown(() {
      work.dispose();
      tester.view.resetDevicePixelRatio();
      tester.view.resetPhysicalSize();
    });
    await tester.pumpWidget(MaterialApp(home: IdeShell(controller: work)));
    await tester.pumpAndSettle();
    expect(tree.listed, ['']);
    expect(find.text('打开 a.txt').hitTestable(), findsOneWidget);
    expect(_key('file.a.txt').hitTestable(), findsOneWidget);
    expect(tree.opened, isEmpty);
  }

  void idle(String directory) {
    expect(tree.opened, isEmpty);
    expect(work.tabs, isEmpty);
    expect(work.directory, directory);
    expect(tree.files.writes, 0);
  }

  testWidgets(
    'the displayed a.txt button cannot synthesize unlisted src/a.txt after directory change',
    (tester) async {
      await mount(tester);
      await work.browse('src');
      // The new listing is ready but the old button is still on the screen.
      expect(work.snapshot!.entries.single.name, 'main.dart');
      expect(find.text('打开 a.txt').hitTestable(), findsOneWidget);
      await tester.tap(_key('openFirst'));
      await tester.pumpAndSettle();
      idle('src');
      expect(find.text('打开 main.dart'), findsOneWidget);
    },
  );

  testWidgets(
    'pending directory change cannot splice the old name into the loading directory',
    (tester) async {
      await mount(tester);
      tree.hold = true;
      final reading = work.browse('src');
      expect(work.loading, isTrue);
      expect(work.snapshot, isNull);
      expect(find.text('打开 a.txt').hitTestable(), findsOneWidget);
      await tester.tap(_key('openFirst'));
      tree.pending.complete(tree.src);
      await reading;
      await tester.pumpAndSettle();
      idle('src');
    },
  );

  testWidgets(
    'press on a.txt and release after new folder paint cannot open main.dart',
    (tester) async {
      await mount(tester);
      final down = await tester.startGesture(
        tester.getCenter(_key('openFirst')),
      );
      await tester.pump(const Duration(milliseconds: 25));
      await work.browse('src');
      await tester.pump();
      expect(find.text('打开 main.dart'), findsOneWidget);
      await down.up();
      await tester.pumpAndSettle();
      idle('src');
    },
  );

  testWidgets(
    'a refreshed root that removed a.txt retires its old first-file action',
    (tester) async {
      await mount(tester);
      tree.replace = true;
      await work.refresh();
      expect(work.snapshot!.entries.single.name, 'b.txt');
      await tester.tap(_key('openFirst'));
      await tester.pumpAndSettle();
      idle('');
    },
  );

  testWidgets(
    'leaving then returning to the same root snapshot retires its old first-file action',
    (tester) async {
      await mount(tester);
      await work.browse('src');
      await work.browse('');
      expect(work.snapshot, same(tree.root));
      await tester.tap(_key('openFirst'));
      await tester.pumpAndSettle();
      idle('');
    },
  );

  testWidgets(
    'a former empty editor cannot open a.txt over a newly active b.txt draft',
    (tester) async {
      await mount(tester);
      await work.open('b.txt');
      final draft = work.current!..text.text = 'draft B';
      await tester.tap(_key('openFirst'));
      await tester.pumpAndSettle();
      expect(tree.opened, ['b.txt']);
      expect(work.current, same(draft));
      expect(draft.text.text, 'draft B');
      expect(tree.files.writes, 0);
    },
  );

  testWidgets(
    'an old explorer file row cannot open a.txt after src became current',
    (tester) async {
      await mount(tester);
      await work.browse('src');
      await tester.tap(_key('file.a.txt'));
      await tester.pumpAndSettle();
      idle('src');
    },
  );

  testWidgets(
    'an old folder row cannot replace the current directory before paint',
    (tester) async {
      await mount(tester);
      await work.browse('other');
      await tester.tap(_key('file.src'));
      await tester.pumpAndSettle();
      expect(tree.listed, ['', 'other']);
      idle('other');
    },
  );
}

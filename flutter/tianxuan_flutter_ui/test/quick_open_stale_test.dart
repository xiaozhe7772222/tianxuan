import 'package:flutter/services.dart' show LogicalKeyboardKey, TextInputAction;
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:tianxuan_flutter_ui/tianxuan_flutter_ui.dart';

import 'support/memory_files.dart';

Finder _key(String name) => find.byKey(ValueKey('ide.' + name));

class _Results implements WorkspaceFiles {
  final store = MemoryFiles();
  final opened = <String>[];
  final listed = <String>[];
  DirectorySnapshot root = DirectorySnapshot(const [
    WorkspaceEntry('a.txt'),
    WorkspaceEntry('b.txt'),
  ]);

  @override
  Future<DirectorySnapshot> list(String project, String directory) async {
    listed.add(directory);
    if (directory.isEmpty) return root;
    return store.list(project, directory);
  }

  @override
  Future<WorkspaceDocument> open(String project, String relativePath) {
    opened.add(relativePath);
    return store.open(project, relativePath);
  }
}

void main() {
  late _Results files;
  late WorkspaceController work;

  Future<void> mount(WidgetTester tester, {bool alreadyOpen = false}) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(1080, 720);
    files = _Results();
    work = WorkspaceController(project: 'desk', files: files);
    addTearDown(() {
      work.dispose();
      tester.view.resetDevicePixelRatio();
      tester.view.resetPhysicalSize();
    });
    if (alreadyOpen) await work.open('a.txt');
    await tester.pumpWidget(MaterialApp(home: IdeShell(controller: work)));
    await tester.pumpAndSettle();
    await tester.tap(_key('find'));
    await tester.pumpAndSettle();
    expect(_key('finder.item.a.txt'), findsOneWidget);
    expect(
      tester.widget<TextField>(_key('finder.input')).focusNode!.hasFocus,
      isTrue,
    );
  }

  void noSelection(WidgetTester tester) {
    expect(files.opened, isEmpty);
    expect(files.store.writes, 0);
    expect(work.tabs, isEmpty);
    expect(_key('finder'), findsOneWidget);
    expect(tester.takeException(), isNull);
  }

  for (final (name, key) in [
    ('Enter', LogicalKeyboardKey.enter),
    ('numpad Enter', LogicalKeyboardKey.numpadEnter),
    ('Go', null),
  ]) {
    testWidgets(
      '$name cannot open an unpainted replacement for the displayed result',
      (tester) async {
        await mount(tester);
        await work.browse('src');
        expect(work.snapshot!.entries.single.name, 'main.dart');
        expect(_key('finder.item.a.txt'), findsOneWidget);
        expect(_key('finder.item.src/main.dart'), findsNothing);
        if (key == null) {
          await tester.testTextInput.receiveAction(TextInputAction.go);
        } else {
          await tester.sendKeyEvent(key);
        }
        await tester.pumpAndSettle();
        noSelection(tester);
        expect(files.listed, ['', 'src']);
        expect(_key('finder.item.src/main.dart'), findsOneWidget);
      },
    );
  }

  testWidgets(
    'an old Enter cannot reopen a retired tab as an identically named file',
    (tester) async {
      await mount(tester, alreadyOpen: true);
      expect(work.close(work.current!), isTrue);
      expect(_key('finder.item.a.txt'), findsOneWidget);
      await tester.sendKeyEvent(LogicalKeyboardKey.enter);
      await tester.pumpAndSettle();
      expect(files.opened, ['a.txt']);
      expect(work.tabs, isEmpty);
      expect(_key('finder'), findsOneWidget);
      expect(files.store.writes, 0);
    },
  );

  testWidgets(
    'a press on an open tab cannot turn into a fresh document read after painting the same path',
    (tester) async {
      await mount(tester, alreadyOpen: true);
      final row = _key('finder.item.a.txt');
      final point = tester.getCenter(row);
      final down = await tester.startGesture(point);
      await tester.pump(const Duration(milliseconds: 25));
      expect(work.close(work.current!), isTrue);
      await tester.pump();
      expect(tester.getRect(row).contains(point), isTrue);
      await down.up();
      await tester.pumpAndSettle();
      expect(files.opened, ['a.txt']);
      expect(work.tabs, isEmpty);
      expect(_key('finder'), findsOneWidget);
      expect(files.store.writes, 0);
    },
  );

  testWidgets(
    'Enter cannot become a folder navigation when the visible file becomes a folder',
    (tester) async {
      await mount(tester);
      files.root = DirectorySnapshot(const [
        WorkspaceEntry('a.txt', isDirectory: true),
      ]);
      await work.refresh();
      expect(_key('finder.item.a.txt'), findsOneWidget);
      await tester.sendKeyEvent(LogicalKeyboardKey.enter);
      await tester.pumpAndSettle();
      expect(files.listed, ['', '']);
      noSelection(tester);
      expect(_key('finder.folder.a.txt'), findsOneWidget);
    },
  );

  testWidgets(
    'a transient replacement does not restore the previous Enter command without a frame',
    (tester) async {
      await mount(tester);
      final root = files.root;
      await work.browse('src');
      await work.browse('');
      expect(work.snapshot, same(root));
      await tester.sendKeyEvent(LogicalKeyboardKey.enter);
      await tester.pumpAndSettle();
      noSelection(tester);
      expect(files.listed, ['', 'src', '']);
    },
  );
  testWidgets(
    'a retained Go callback cannot target a replacement painted after its frame',
    (tester) async {
      await mount(tester);
      final oldGo = tester.widget<TextField>(_key('finder.input')).onSubmitted!;
      await work.browse('src');
      await tester.pumpAndSettle();
      expect(_key('finder.item.src/main.dart'), findsOneWidget);
      oldGo('');
      await tester.pumpAndSettle();
      noSelection(tester);
      expect(files.listed, ['', 'src']);
    },
  );

  testWidgets(
    'a held unselected file cannot survive a listing round trip behind a stable tab',
    (tester) async {
      await mount(tester, alreadyOpen: true);
      final row = _key('finder.item.b.txt');
      final point = tester.getCenter(row);
      final gesture = await tester.startGesture(point);
      await tester.pump(const Duration(milliseconds: 25));
      final draft = work.current!;
      await work.browse('src');
      await work.browse('');
      await tester.pump();
      expect(tester.getRect(row).contains(point), isTrue);
      await gesture.up();
      await tester.pumpAndSettle();
      expect(files.opened, ['a.txt']);
      expect(files.listed, ['', 'src', '']);
      expect(work.current, same(draft));
      expect(_key('finder'), findsOneWidget);
      expect(files.store.writes, 0);
    },
  );

  testWidgets(
    'a held tab does not switch to another buffer at its former path',
    (tester) async {
      await mount(tester, alreadyOpen: true);
      final row = _key('finder.item.a.txt');
      final point = tester.getCenter(row);
      final gesture = await tester.startGesture(point);
      await tester.pump(const Duration(milliseconds: 25));
      final old = work.current!;
      expect(work.close(old), isTrue);
      await work.open('a.txt');
      final replacement = work.current!;
      expect(replacement, isNot(same(old)));
      await work.open('b.txt');
      final other = work.current!;
      await tester.pump();
      expect(tester.getRect(row).contains(point), isTrue);
      await gesture.up();
      await tester.pumpAndSettle();
      expect(work.current, same(other));
      expect(files.opened, ['a.txt', 'a.txt', 'b.txt']);
      expect(_key('finder'), findsOneWidget);
      expect(files.store.writes, 0);
    },
  );
  for (final arrow in [true, false]) {
    final action = arrow ? 'Arrow then Enter' : 'filter then Go';
    testWidgets('$action cannot pick an unseen neighbor behind a stable tab', (
      tester,
    ) async {
      await mount(tester, alreadyOpen: true);
      final tab = work.current!;
      await work.browse('src');
      expect(_key('finder.item.b.txt'), findsOneWidget);
      expect(_key('finder.item.src/main.dart'), findsNothing);
      if (arrow) {
        await tester.sendKeyEvent(LogicalKeyboardKey.arrowDown);
        await tester.sendKeyEvent(LogicalKeyboardKey.enter);
      } else {
        tester.testTextInput.updateEditingValue(
          const TextEditingValue(
            text: 'main',
            selection: TextSelection.collapsed(offset: 4),
          ),
        );
        await tester.testTextInput.receiveAction(TextInputAction.go);
      }
      await tester.pumpAndSettle();
      expect(files.opened, ['a.txt']);
      expect(files.listed, ['', 'src']);
      expect(work.current, same(tab));
      expect(_key('finder'), findsOneWidget);
      expect(_key('finder.item.src/main.dart'), findsOneWidget);
      expect(files.store.writes, 0);
    });
  }
}

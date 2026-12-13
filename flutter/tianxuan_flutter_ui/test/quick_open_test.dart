import 'dart:async';
import 'dart:ui' show SemanticsAction, Tristate;

import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:tianxuan_flutter_ui/tianxuan_flutter_ui.dart';

import 'support/memory_files.dart';

Finder _key(String name) => find.byKey(ValueKey('ide.' + name));

class _FileProbe implements WorkspaceFiles {
  final host = MemoryFiles();
  final listings = <String>[];
  DirectorySnapshot? root;
  WorkspaceFault? nextError;
  Completer<DirectorySnapshot>? nextList;

  @override
  Future<DirectorySnapshot> list(String project, String directory) async {
    listings.add(directory);
    final failed = nextError;
    nextError = null;
    if (failed != null) throw failed;
    final delay = nextList;
    nextList = null;
    if (delay != null) return delay.future;
    if (directory.isEmpty && root != null) return root!;
    return host.list(project, directory);
  }

  @override
  Future<WorkspaceDocument> open(String project, String relativePath) =>
      host.open(project, relativePath);
}

void main() {
  late _FileProbe files;
  late WorkspaceController work;

  Future<void> mount(
    WidgetTester tester, {
    double width = 1080,
    DirectorySnapshot? root,
    IdeSurfaces surfaces = const IdeSurfaces(),
  }) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = Size(width, 720);
    addTearDown(() {
      tester.view.resetDevicePixelRatio();
      tester.view.resetPhysicalSize();
      tester.view.resetViewInsets();
      tester.platformDispatcher.clearTextScaleFactorTestValue();
    });
    files = _FileProbe()..root = root;
    work = WorkspaceController(project: 'project', files: files);
    addTearDown(work.dispose);
    await tester.pumpWidget(
      MaterialApp(
        home: IdeShell(controller: work, surfaces: surfaces),
      ),
    );
    await tester.pumpAndSettle();
  }

  Future<void> press(WidgetTester tester, String name) async {
    await tester.tap(_key(name));
    await tester.pumpAndSettle();
  }

  Future<void> key(
    WidgetTester tester,
    LogicalKeyboardKey code, {
    LogicalKeyboardKey? modifier,
  }) async {
    if (modifier != null) await tester.sendKeyDownEvent(modifier);
    await tester.sendKeyEvent(code);
    if (modifier != null) await tester.sendKeyUpEvent(modifier);
    await tester.pumpAndSettle();
  }

  Future<void> quick(WidgetTester tester, {bool meta = false}) async {
    await key(
      tester,
      LogicalKeyboardKey.keyP,
      modifier: meta
          ? LogicalKeyboardKey.metaLeft
          : LogicalKeyboardKey.controlLeft,
    );
    expect(_key('finder'), findsOneWidget);
    expect(
      tester.widget<TextField>(_key('finder.input')).focusNode!.hasFocus,
      isTrue,
    );
  }

  testWidgets(
    'Ctrl+P works on cold launch; folder preview is transient and Enter focuses the editor',
    (tester) async {
      await mount(tester);
      await quick(tester);
      expect(files.listings, ['']);
      await key(tester, LogicalKeyboardKey.enter);
      expect(files.listings, ['', 'src']);
      expect(work.directory, '');
      expect(files.host.reads, 0);
      await tester.enterText(_key('finder.input'), 'MAI');
      await tester.pump();
      expect(_key('finder.item.src/main.dart'), findsOneWidget);
      await key(tester, LogicalKeyboardKey.enter);
      expect(work.current!.path, 'src/main.dart');
      expect(work.directory, 'src');
      expect(files.host.reads, 1);
      expect(
        tester.widget<TextField>(_key('text')).focusNode!.hasFocus,
        isTrue,
      );
      expect(_key('finder'), findsNothing);
    },
  );

  testWidgets(
    'Meta+P, Alt+Up, empty Backspace and Escape preserve dirty text and folder',
    (tester) async {
      await mount(tester);
      await press(tester, 'file.a.txt');
      await tester.enterText(_key('text'), 'draft');
      work.current!.text.selection = const TextSelection.collapsed(offset: 2);
      final tab = work.current!;
      await tester.pump();
      await quick(tester, meta: true);
      expect(_key('finder.item.a.txt'), findsOneWidget);
      await press(tester, 'finder.folder.src');
      await key(
        tester,
        LogicalKeyboardKey.arrowUp,
        modifier: LogicalKeyboardKey.altLeft,
      );
      expect(_key('finder.folder.src'), findsOneWidget);
      await press(tester, 'finder.folder.src');
      await key(tester, LogicalKeyboardKey.backspace);
      expect(_key('finder.folder.src'), findsOneWidget);
      await press(tester, 'finder.folder.src');
      await key(tester, LogicalKeyboardKey.escape);
      expect(_key('finder'), findsNothing);
      expect(work.current, same(tab));
      expect(work.current!.text.text, 'draft');
      expect(work.current!.text.selection.baseOffset, 2);
      expect(work.directory, '');
      expect(work.hasUnsaved, isTrue);
      expect(files.host.reads, 1);
      expect(files.host.writes, 0);
    },
  );

  testWidgets(
    'arrow selection scrolls through a long listing, wraps and exposes selected semantics',
    (tester) async {
      await mount(
        tester,
        width: 390,
        root: DirectorySnapshot([
          for (var i = 0; i < 50; i++) WorkspaceEntry('file-$i.dart'),
        ]),
      );
      files.host.data['file-49.dart'] = 'last';
      await quick(tester);
      await key(tester, LogicalKeyboardKey.arrowUp);
      final last = find.bySemanticsLabel('file-49.dart，文件');
      expect(last, findsOneWidget);
      final data = tester.getSemantics(last).getSemanticsData();
      expect(data.flagsCollection.isSelected, Tristate.isTrue);
      expect(data.hasAction(SemanticsAction.tap), isTrue);
      await key(tester, LogicalKeyboardKey.arrowDown);
      expect(_key('finder.item.file-0.dart'), findsOneWidget);
      await key(tester, LogicalKeyboardKey.arrowUp);
      await key(tester, LogicalKeyboardKey.numpadEnter);
      expect(work.current!.path, 'file-49.dart');
      expect(files.host.reads, 1);
      expect(files.host.writes, 0);
    },
  );

  testWidgets('filename filtering cannot create paths or read file contents', (
    tester,
  ) async {
    await mount(
      tester,
      root: DirectorySnapshot([
        const WorkspaceEntry('demo.txt'),
        const WorkspaceEntry('Demo'),
        const WorkspaceEntry('demo-1'),
        const WorkspaceEntry('源文件.测试'),
      ]),
    );
    files.host.data['Demo'] = 'demo';
    await press(tester, 'find');
    await tester.enterText(_key('finder.input'), '../demo.txt');
    await tester.pump();
    await key(tester, LogicalKeyboardKey.enter);
    expect(find.text('没有匹配的文件或文件夹'), findsOneWidget);
    expect(files.host.reads, 0);
    expect(files.listings, ['']);
    await tester.enterText(_key('finder.input'), 'demo');
    await tester.pump();
    await key(tester, LogicalKeyboardKey.enter);
    expect(work.current!.path, 'Demo');
    expect(files.host.reads, 1);
    expect(files.host.writes, 0);
  });

  testWidgets(
    'open tabs include other folders and never reload a saved or dirty buffer',
    (tester) async {
      await mount(tester);
      await press(tester, 'file.src');
      await press(tester, 'file.src/main.dart');
      await tester.enterText(_key('text'), 'unsaved');
      await work.up();
      await tester.pumpAndSettle();
      await press(tester, 'file.a.txt');
      await quick(tester);
      await tester.enterText(_key('finder.input'), 'src/main');
      await tester.pump();
      await key(tester, LogicalKeyboardKey.enter);
      expect(work.current!.text.text, 'unsaved');
      expect(work.current!.dirty, isTrue);
      expect(files.host.reads, 2);
      expect(files.host.writes, 0);
      expect(work.directory, '');
    },
  );

  testWidgets(
    'active input composition owns Enter; explicit mobile Go opens matching result',
    (tester) async {
      await mount(
        tester,
        width: 360,
        root: DirectorySnapshot([const WorkspaceEntry('源文件.测试')]),
      );
      files.host.data['源文件.测试'] = 'doc';
      await press(tester, 'find');
      tester.testTextInput.updateEditingValue(
        const TextEditingValue(
          text: '源',
          selection: TextSelection.collapsed(offset: 1),
          composing: TextRange(start: 0, end: 1),
        ),
      );
      await tester.pump();
      await key(tester, LogicalKeyboardKey.enter);
      expect(_key('finder'), findsOneWidget);
      expect(files.host.reads, 0);
      tester.testTextInput.updateEditingValue(
        const TextEditingValue(
          text: '源',
          selection: TextSelection.collapsed(offset: 1),
        ),
      );
      await tester.pump();
      await tester.testTextInput.receiveAction(TextInputAction.go);
      await tester.pumpAndSettle();
      expect(work.current!.path, '源文件.测试');
      expect(files.host.reads, 1);
    },
  );

  testWidgets(
    'short screens, large text, retry and cancellation do not corrupt the explorer',
    (tester) async {
      await mount(tester, width: 320);
      tester.platformDispatcher.textScaleFactorTestValue = 1.6;
      await press(tester, 'find');
      files.nextError = WorkspaceFault.denied;
      await press(tester, 'finder.folder.src');
      expect(_key('finder.retry'), findsOneWidget);
      expect(work.listFault, isNull);
      tester.view.viewInsets = const FakeViewPadding(bottom: 545);
      await tester.pumpAndSettle();
      expect(tester.takeException(), isNull);
      final slow = Completer<DirectorySnapshot>();
      files.nextList = slow;
      await press(tester, 'finder.retry');
      await press(tester, 'finder.close');
      slow.complete(DirectorySnapshot([const WorkspaceEntry('late')]));
      await tester.pumpAndSettle();
      expect(tester.takeException(), isNull);
      expect(work.directory, '');
      expect(work.snapshot!.entries.first.name, 'src');
      expect(files.host.reads, 0);
    },
  );

  testWidgets(
    'terminal keyboard stays with the host; explicit search button remains available',
    (tester) async {
      await mount(
        tester,
        width: 390,
        surfaces: IdeSurfaces(
          terminal: (_, session) =>
              const TextField(key: ValueKey('terminal.fixture')),
        ),
      );
      await press(tester, 'panel.terminal');
      await tester.tap(find.byKey(const ValueKey('terminal.fixture')));
      await tester.pumpAndSettle();
      await key(
        tester,
        LogicalKeyboardKey.keyP,
        modifier: LogicalKeyboardKey.controlLeft,
      );
      expect(_key('finder'), findsNothing);
      await press(tester, 'find');
      expect(_key('finder'), findsOneWidget);
      await tester.binding.handlePopRoute();
      await tester.pumpAndSettle();
      expect(find.byKey(const ValueKey('terminal.fixture')), findsOneWidget);
      expect(files.host.writes, 0);
    },
  );

  testWidgets(
    'host notification cannot re-order a pending selection onto an unrelated file',
    (tester) async {
      await mount(tester);
      await quick(tester);
      await key(tester, LogicalKeyboardKey.arrowDown);
      await work.open('b.txt');
      await tester.pumpAndSettle();
      await key(tester, LogicalKeyboardKey.enter);
      expect(work.current!.path, 'a.txt');
    },
  );

  testWidgets(
    'switching the host project dismisses only the old project picker',
    (tester) async {
      await mount(tester);
      await quick(tester);
      await tester.enterText(_key('finder.input'), 'secret-name');
      final replacement = WorkspaceController(
        project: 'other',
        files: MemoryFiles(),
      );
      addTearDown(replacement.dispose);
      await tester.pumpWidget(
        MaterialApp(home: IdeShell(controller: replacement)),
      );
      await tester.pumpAndSettle();
      expect(_key('finder'), findsNothing);
      expect(find.text('secret-name'), findsNothing);
      expect(find.text('other'), findsOneWidget);
      expect(files.host.reads, 0);
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets(
    'rotation through 599/600 and 839/840 keeps picker query and active file',
    (tester) async {
      await mount(tester, width: 1280);
      await press(tester, 'file.b.txt');
      await quick(tester);
      await tester.enterText(_key('finder.input'), 'a.TXT');
      for (final width in [320, 599, 600, 839, 840, 960, 1280]) {
        tester.view.physicalSize = Size(width.toDouble(), 630);
        await tester.pumpAndSettle();
        expect(_key('finder.item.a.txt'), findsOneWidget);
        expect(_key('finder.item.b.txt'), findsNothing);
        expect(work.current!.path, 'b.txt');
        expect(tester.takeException(), isNull);
      }
      await tester.tap(_key('finder.item.a.txt'));
      await tester.pumpAndSettle();
      expect(work.current!.path, 'a.txt');
    },
  );

  testWidgets(
    'going up invalidates a pending preview without changing the real tree',
    (tester) async {
      await mount(tester);
      await quick(tester);
      final slow = Completer<DirectorySnapshot>();
      files.nextList = slow;
      await press(tester, 'finder.folder.src');
      await press(tester, 'finder.up');
      expect(files.listings, ['', 'src', '']);
      slow.complete(DirectorySnapshot([const WorkspaceEntry('late')]));
      await tester.pumpAndSettle();
      expect(_key('finder.item.src/late'), findsNothing);
      expect(_key('finder.item.a.txt'), findsOneWidget);
      expect(work.directory, '');
      expect(work.listFault, isNull);
      expect(files.host.reads, 0);
      await key(tester, LogicalKeyboardKey.escape);
      expect(_key('finder'), findsNothing);
    },
  );

  testWidgets(
    'a draft and a new directory at its former path have separate identities',
    (tester) async {
      await mount(tester);
      await press(tester, 'file.a.txt');
      await tester.enterText(_key('text'), 'draft');
      files.root = DirectorySnapshot([
        const WorkspaceEntry('a.txt', isDirectory: true),
      ]);
      await work.refresh();
      await tester.pumpAndSettle();
      await quick(tester);
      expect(_key('finder.item.a.txt'), findsOneWidget);
      expect(_key('finder.folder.a.txt'), findsOneWidget);
      await press(tester, 'finder.folder.a.txt');
      expect(_key('finder.item.a.txt/main.dart'), findsOneWidget);
      await press(tester, 'finder.item.a.txt');
      expect(work.current!.text.text, 'draft');
      expect(work.current!.dirty, isTrue);
      expect(files.host.reads, 1);
      expect(files.host.writes, 0);
      expect(work.directory, '');
    },
  );
}

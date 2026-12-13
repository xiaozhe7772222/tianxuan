import 'dart:async';

import 'package:material_ui/material_ui.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:tianxuan_flutter_ui/tianxuan_flutter_ui.dart';

import 'support/memory_files.dart';

Finder key(String name) => find.byKey(ValueKey<String>('ide.' + name));

Future<void> resize(
  WidgetTester tester,
  double width, [
  double height = 720,
]) async {
  tester.view.physicalSize = Size(width, height);
  await tester.pumpAndSettle();
}

Future<void> press(WidgetTester tester, String name) async {
  await tester.tap(key(name));
  await tester.pumpAndSettle();
}

void main() {
  late WorkspaceController work;
  late MemoryFiles files;
  late int exits;

  Future<void> mount(
    WidgetTester tester, {
    double width = 1280,
    IdeSurfaces surfaces = const IdeSurfaces(),
    bool onExit = false,
  }) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = Size(width, 720);
    addTearDown(() {
      tester.view.resetPhysicalSize();
      tester.view.resetDevicePixelRatio();
      tester.view.resetViewInsets();
    });
    files = MemoryFiles();
    work = WorkspaceController(project: '项目一', files: files);
    exits = 0;
    addTearDown(work.dispose);
    await tester.pumpWidget(
      MaterialApp(
        home: IdeShell(
          controller: work,
          surfaces: surfaces,
          onExit: onExit ? () => exits++ : null,
        ),
      ),
    );
    await tester.pumpAndSettle();
  }

  testWidgets('browse, edit, save, close and reopen a real controller buffer', (
    tester,
  ) async {
    await mount(tester);
    await press(tester, 'file.src');
    await press(tester, 'file.src/main.dart');
    expect(key('text'), findsOneWidget);
    await tester.enterText(key('text'), 'void main() => print(2);');
    await tester.pump();
    expect(find.text('未保存'), findsOneWidget);
    await press(tester, 'save');
    expect(files.data['src/main.dart'], 'void main() => print(2);');
    await press(tester, 'close');
    expect(work.current, isNull);
    expect(work.directory, 'src');
    await press(tester, 'file.src/main.dart');
    expect(work.current!.text.text, 'void main() => print(2);');
    expect(files.reads, 2);
    expect(files.projects, {'项目一'});
  });

  testWidgets('compact, rail and wide layouts retain draft and selection', (
    tester,
  ) async {
    await mount(tester, width: 320);
    await press(tester, 'file.a.txt');
    await tester.enterText(key('text'), 'draft');
    work.current!.text.selection = const TextSelection.collapsed(offset: 2);
    for (final width in [320, 599, 600, 839, 840, 959, 960, 1280, 390]) {
      await resize(tester, width.toDouble());
      expect(work.current!.text.selection.baseOffset, 2);
      expect(key('text'), findsOneWidget);
      expect(key('files'), width >= 840 ? findsOneWidget : findsNothing);
      expect(tester.takeException(), isNull);
    }
    expect(work.current!.text.text, 'draft');
    expect(files.reads, 1);
    expect(key('panel.terminal'), findsNothing);
    expect(key('panel.browser'), findsNothing);
    expect(key('panel.diff'), findsNothing);
  });

  testWidgets(
    'tabs retain independent edits and Ctrl+S only saves the focused editor',
    (tester) async {
      await mount(tester);
      await press(tester, 'file.a.txt');
      await tester.enterText(key('text'), 'one');
      await press(tester, 'file.b.txt');
      await tester.enterText(key('text'), 'two');
      await press(tester, 'tab.a.txt');
      expect(work.current!.text.text, 'one');
      await tester.tap(key('text'));
      await tester.sendKeyDownEvent(LogicalKeyboardKey.controlLeft);
      await tester.sendKeyEvent(LogicalKeyboardKey.keyS);
      await tester.sendKeyUpEvent(LogicalKeyboardKey.controlLeft);
      await tester.pumpAndSettle();
      expect(files.data['a.txt'], 'one');
      expect(files.data['b.txt'], 'beta');
      await press(tester, 'tab.b.txt');
      expect(work.current!.text.text, 'two');
    },
  );

  testWidgets(
    'host surfaces mount lazily and retain state across resize and tool swaps',
    (tester) async {
      var instances = 0;
      final observed = <IdeSession>[];
      await mount(
        tester,
        surfaces: IdeSurfaces(
          terminal: (_, session) {
            observed.add(session);
            return _Counter(onCreate: () => instances++);
          },
          browser: (_, session) => Text('browser:' + session.project),
          chat: (_, session) => Text('chat:' + session.project),
          diff: (_, session) => Text('diff:' + (session.path ?? '')),
        ),
      );
      expect(instances, 0);
      await press(tester, 'file.a.txt');
      await tester.enterText(key('text'), 'still here');
      await press(tester, 'panel.terminal');
      expect(instances, 1);
      expect(observed.last.visible, isTrue);
      expect(observed.last.path, 'a.txt');
      expect(observed.last.project, '项目一');
      await tester.tap(find.text('count:0'));
      await tester.pump();
      expect(find.text('count:1'), findsOneWidget);
      await press(tester, 'panel.browser');
      expect(observed.last.visible, isFalse);
      expect(find.text('browser:项目一'), findsOneWidget);
      expect(find.text('count:1'), findsNothing);
      await press(tester, 'panel.chat');
      expect(find.text('chat:项目一'), findsOneWidget);
      await press(tester, 'panel.diff');
      expect(find.text('diff:a.txt'), findsOneWidget);
      await resize(tester, 800);
      await press(tester, 'panel.terminal');
      expect(key('text'), findsNothing);
      await resize(tester, 959);
      expect(key('text'), findsNothing);
      await resize(tester, 960);
      expect(key('text'), findsOneWidget);
      await resize(tester, 320);
      expect(find.text('count:1'), findsOneWidget);
      expect(instances, 1);
      await press(tester, 'panel.editor');
      expect(work.current!.text.text, 'still here');
      expect(work.hasUnsaved, isTrue);
      expect(files.reads, 1);
    },
  );

  testWidgets('browser back consumes history, then panel, then host', (
    tester,
  ) async {
    var calls = 0;
    await mount(
      tester,
      width: 390,
      onExit: true,
      surfaces: IdeSurfaces(
        browser: (_, session) => const Text('frame'),
        browserBack: () => ++calls == 1,
      ),
    );
    await press(tester, 'panel.browser');
    await tester.binding.handlePopRoute();
    await tester.pumpAndSettle();
    expect(find.text('frame'), findsOneWidget);
    await tester.binding.handlePopRoute();
    await tester.pumpAndSettle();
    expect(find.text('frame'), findsNothing);
    expect(exits, 0);
    await tester.binding.handlePopRoute();
    await tester.pumpAndSettle();
    expect(exits, 1);
  });

  testWidgets(
    'dirty close preserves draft on failure and requires explicit discard',
    (tester) async {
      await mount(tester);
      await press(tester, 'file.a.txt');
      await tester.enterText(key('text'), 'draft');
      files.data['a.txt'] = 'external';
      await press(tester, 'close');
      await tester.tap(find.text('保存并关闭'));
      await tester.pumpAndSettle();
      expect(find.text(WorkspaceFault.conflict.message), findsOneWidget);
      expect(work.current!.text.text, 'draft');
      await press(tester, 'close');
      await tester.tap(find.text('继续编辑'));
      await tester.pumpAndSettle();
      expect(work.hasUnsaved, isTrue);
      await press(tester, 'close');
      await tester.tap(find.text('放弃修改'));
      await tester.pumpAndSettle();
      expect(work.current, isNull);
      expect(files.data['a.txt'], 'external');
    },
  );

  testWidgets(
    'save-and-exit waits for commit and refuses to drop a newer draft',
    (tester) async {
      await mount(tester, onExit: true);
      await press(tester, 'file.a.txt');
      await tester.enterText(key('text'), 'saving');
      files.writeGate = Completer<void>();
      await tester.pump();
      await tester.binding.handlePopRoute();
      await tester.pumpAndSettle();
      await tester.tap(find.text('保存并关闭'));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 500));
      expect(work.writing, isTrue);
      expect(exits, 0);
      await tester.enterText(key('text'), 'latest');
      files.writeGate!.complete();
      await tester.pumpAndSettle();
      expect(files.data['a.txt'], 'saving');
      expect(work.current!.text.text, 'latest');
      expect(exits, 0);
      await tester.binding.handlePopRoute();
      await tester.pumpAndSettle();
      await tester.tap(find.text('保存并关闭'));
      await tester.pumpAndSettle();
      expect(exits, 1);
      expect(files.data['a.txt'], 'latest');
    },
  );

  testWidgets(
    'short compact window and IME preserve editing without second navigation',
    (tester) async {
      await mount(tester, width: 360);
      await press(tester, 'file.b.txt');
      await tester.enterText(key('text'), 'hello');
      tester.view.viewInsets = const FakeViewPadding(bottom: 370);
      await resize(tester, 360, 570);
      expect(key('panel.files'), findsNothing);
      expect(find.byTooltip('切换面板'), findsOneWidget);
      expect(key('text'), findsOneWidget);
      expect(work.current!.text.text, 'hello');
      expect(tester.takeException(), isNull);
    },
  );
}

class _Counter extends StatefulWidget {
  const _Counter({required this.onCreate});
  final VoidCallback onCreate;
  @override
  State<_Counter> createState() => _CounterState();
}

class _CounterState extends State<_Counter> {
  int count = 0;
  @override
  void initState() {
    super.initState();
    widget.onCreate();
  }

  @override
  Widget build(BuildContext context) => TextButton(
    onPressed: () => setState(() => count++),
    child: Text('count:' + count.toString()),
  );
}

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
  testWidgets(
    'first launch on phone, rail and tablet does not load any tool or file',
    (tester) async {
      await mount(tester, width: 320);
      for (final width in [320, 360, 599, 600, 839, 840, 1280]) {
        await resize(tester, width.toDouble());
        expect(key('file.a.txt'), findsOneWidget);
        expect(key('panel.draft'), findsNothing);
        expect(key('panel.diff'), findsNothing);
        expect(key('openFirst'), width >= 840 ? findsOneWidget : findsNothing);
        expect(tester.takeException(), isNull);
      }
      expect(files.reads, isZero);
      expect(files.writes, isZero);
      await press(tester, 'openFirst');
      expect(files.reads, 1);
      expect(work.current!.path, 'a.txt');
    },
  );

  testWidgets(
    'local comparison updates live, survives compact switch, and rebases only after save',
    (tester) async {
      await mount(tester);
      await press(tester, 'file.a.txt');
      await tester.enterText(key('text'), 'changed');
      await tester.pump();
      await press(tester, 'panel.draft');
      expect(find.text('上次读取或保存 → 当前草稿（非 Git）'), findsOneWidget);
      expect(find.text('alpha'), findsOneWidget);
      expect(find.text('+1'), findsOneWidget);
      expect(find.text('−1'), findsOneWidget);
      await tester.enterText(key('text'), 'changed\nagain');
      await tester.pump(const Duration(milliseconds: 200));
      expect(find.text('again'), findsOneWidget);
      expect(find.text('+2'), findsOneWidget);
      await resize(tester, 360);
      expect(key('text'), findsNothing);
      expect(key('draftView'), findsOneWidget);
      await resize(tester, 1280);
      expect(files.writes, 0);
      expect(files.reads, 1);
      await press(tester, 'save');
      expect(find.text('草稿与上次读取或保存的内容一致'), findsOneWidget);
      expect(work.current!.savedText, 'changed\nagain');
      expect(files.writes, 1);
      expect(files.reads, 1);
    },
  );

  testWidgets(
    'external conflict cannot silently replace the local comparison base',
    (tester) async {
      await mount(tester);
      await press(tester, 'file.a.txt');
      await tester.enterText(key('text'), 'draft');
      await tester.pump();
      await press(tester, 'panel.draft');
      files.data['a.txt'] = 'external';
      await press(tester, 'save');
      expect(find.text(WorkspaceFault.conflict.message), findsOneWidget);
      expect(find.text('alpha'), findsOneWidget);
      expect(work.current!.savedText, 'alpha');
      expect(work.current!.text.text, 'draft');
      expect(files.data['a.txt'], 'external');
    },
  );

  testWidgets(
    'wrap changes real horizontal scroll extent and preserves per-file font',
    (tester) async {
      await mount(tester, width: 360);
      await press(tester, 'file.a.txt');
      final long = 'long🧭line' * 50;
      await tester.enterText(key('text'), long);
      await tester.pumpAndSettle();
      double horizontalExtent() => tester
          .state<ScrollableState>(
            find
                .descendant(
                  of: key('horizontal'),
                  matching: find.byType(Scrollable),
                )
                .first,
          )
          .position
          .maxScrollExtent;
      expect(horizontalExtent(), greaterThan(500));
      final buffer = work.current!;
      expect(buffer.wrap, isFalse);
      expect(buffer.font, 13);
      await press(tester, 'options');
      await press(tester, 'wrap');
      expect(buffer.wrap, isTrue);
      expect(horizontalExtent(), 0);
      await press(tester, 'options');
      await press(tester, 'larger');
      expect(buffer.font, 14);
      expect(tester.widget<TextField>(key('text')).style!.fontSize, 14);
      await resize(tester, 960);
      await press(tester, 'file.b.txt');
      expect(work.current!.font, 13);
      expect(work.current!.wrap, isFalse);
      await press(tester, 'tab.a.txt');
      expect(work.current!.font, 14);
      expect(work.current!.wrap, isTrue);
      expect(work.current!.text.text, long);
      await press(tester, 'options');
      await press(tester, 'resetSize');
      expect(buffer.font, 13);
      work.setEditorFont(buffer, 100);
      expect(buffer.font, 28);
      work.setEditorFont(buffer, -100);
      expect(buffer.font, 10);
      work.setEditorFont(buffer, double.nan);
      expect(buffer.font, 10);
      expect(files.writes, 0);
    },
  );

  testWidgets(
    'two-pointer scaling changes only the current file font and not its content',
    (tester) async {
      await mount(tester);
      await press(tester, 'file.a.txt');
      final center = tester.getCenter(key('text'));
      final first = await tester.startGesture(
        center - const Offset(30, 0),
        pointer: 11,
      );
      final second = await tester.startGesture(
        center + const Offset(30, 0),
        pointer: 12,
      );
      await second.moveTo(center + const Offset(90, 0));
      await tester.pump();
      await first.up();
      await second.up();
      await tester.pumpAndSettle();
      expect(work.current!.font, closeTo(26, .01));
      expect(work.current!.text.text, 'alpha');
      expect(work.hasUnsaved, isFalse);
    },
  );
  testWidgets(
    'large text, tiny split window and keyboard keep all diff content scrollable',
    (tester) async {
      tester.platformDispatcher.textScaleFactorTestValue = 1.8;
      addTearDown(tester.platformDispatcher.clearTextScaleFactorTestValue);
      await mount(tester, width: 320);
      await press(tester, 'file.a.txt');
      await tester.enterText(key('text'), '替换文本\n下一行');
      await tester.pump();
      await press(tester, 'panel.draft');
      await resize(tester, 320, 164);
      expect(key('draftView'), findsOneWidget);
      expect(tester.takeException(), isNull);
      await resize(tester, 320, 720);
      expect(find.text('下一行'), findsOneWidget);
      expect(tester.takeException(), isNull);
      await press(tester, 'panel.editor');
      tester.view.viewInsets = const FakeViewPadding(bottom: 210);
      await tester.pumpAndSettle();
      expect(find.byTooltip('切换面板'), findsOneWidget);
      expect(key('panel.draft'), findsNothing);
    },
  );

  testWidgets(
    'changing files while a draft refresh is pending cannot display stale text',
    (tester) async {
      await mount(tester);
      await press(tester, 'file.a.txt');
      await press(tester, 'file.b.txt');
      await press(tester, 'panel.draft');
      await tester.enterText(key('text'), 'older-pending-draft');
      await tester.pump();
      await tester.tap(key('tab.a.txt'));
      await tester.pump(const Duration(milliseconds: 250));
      expect(work.current!.path, 'a.txt');
      expect(find.text('older-pending-draft'), findsNothing);
      expect(find.text('草稿与上次读取或保存的内容一致'), findsOneWidget);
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

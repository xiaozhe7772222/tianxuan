import 'dart:async';

import 'package:flutter/services.dart' show LogicalKeyboardKey, SystemChannels;
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:tianxuan_flutter_ui/tianxuan_flutter_ui.dart';

import 'support/memory_files.dart';

Finder _key(String name) => find.byKey(ValueKey('ide.' + name));

void main() {
  late MemoryFiles files;
  late WorkspaceController work;
  late EditorBuffer editor;
  late int platformPops;
  late int pagePops;

  Future<void> mount(
    WidgetTester tester, {
    bool pushed = false,
    bool open = true,
  }) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(1080, 720);
    platformPops = 0;
    pagePops = 0;
    final messenger = tester.binding.defaultBinaryMessenger;
    messenger.setMockMethodCallHandler(SystemChannels.platform, (call) async {
      if (call.method == 'SystemNavigator.pop') platformPops++;
      return null;
    });
    files = MemoryFiles();
    work = WorkspaceController(project: 'desk', files: files);
    addTearDown(() {
      messenger.setMockMethodCallHandler(SystemChannels.platform, null);
      work.dispose();
      tester.view.resetPhysicalSize();
      tester.view.resetDevicePixelRatio();
    });
    final nav = GlobalKey<NavigatorState>();
    final page = Scaffold(
      body: SafeArea(child: IdeShell(controller: work)),
    );
    await tester.pumpWidget(
      MaterialApp(
        navigatorKey: nav,
        home: pushed ? const Scaffold(body: Text('previous page')) : page,
      ),
    );
    if (pushed) {
      unawaited(
        nav.currentState!
            .push(MaterialPageRoute<void>(builder: (_) => page))
            .then((_) {
              pagePops++;
            }),
      );
    }
    await tester.pumpAndSettle();
    if (open) {
      await tester.tap(_key('file.a.txt'));
      await tester.pumpAndSettle();
      editor = work.current!;
      await tester.showKeyboard(_key('text'));
      await tester.pumpAndSettle();
    }
    expect(nav.currentState!.canPop(), pushed);
    expect(work.hasUnsaved, isFalse);
  }

  void typeBeforePaint(WidgetTester tester) {
    tester.testTextInput.updateEditingValue(
      const TextEditingValue(
        text: 'alpha!',
        selection: TextSelection.collapsed(offset: 6),
      ),
    );
    expect(editor.text.text, 'alpha!');
    expect(work.hasUnsaved, isTrue);
    // The model has changed, but the last rendered toolbar is still clean.
    expect(tester.widget<IconButton>(_key('save')).onPressed, isNull);
  }

  Future<void> saveKeys(WidgetTester tester) async {
    await tester.sendKeyDownEvent(LogicalKeyboardKey.controlLeft);
    await tester.sendKeyEvent(LogicalKeyboardKey.keyS);
    await tester.sendKeyUpEvent(LogicalKeyboardKey.controlLeft);
    expect(files.writes, 1);
  }

  for (final pushed in [false, true]) {
    final name = pushed ? 'pushed editor' : 'home editor';
    testWidgets('$name must confirm a first edit before a same-frame Back', (
      tester,
    ) async {
      await mount(tester, pushed: pushed);
      typeBeforePaint(tester);
      final handled = await tester.binding.handlePopRoute();
      await tester.pumpAndSettle();
      expect((platformPops, pagePops), (0, 0));
      expect(handled, isTrue);
      expect(find.text('保存修改？'), findsOneWidget);
      await tester.tap(find.text('继续编辑'));
      await tester.pumpAndSettle();
      expect(work.current, same(editor));
      expect(editor.text.text, 'alpha!');
      expect(work.hasUnsaved, isTrue);
      expect(files.writes, 0);
      expect(files.data['a.txt'], 'alpha');
      expect(tester.takeException(), isNull);
    });
  }

  testWidgets(
    'an immediate Back cannot exit while a first shortcut save is pending',
    (tester) async {
      await mount(tester);
      typeBeforePaint(tester);
      final gate = files.writeGate = Completer<void>();
      await saveKeys(tester);
      expect(editor.saving, isTrue);
      final handled = await tester.binding.handlePopRoute();
      await tester.pump();
      final exits = (platformPops, pagePops);
      expect(files.data['a.txt'], 'alpha');
      gate.complete();
      await tester.pumpAndSettle();
      expect(exits, (0, 0));
      expect(handled, isTrue);
      expect((platformPops, pagePops), (0, 0));
      expect(files.writes, 1);
      expect(files.data['a.txt'], 'alpha!');
      expect(work.hasUnsaved, isFalse);
      expect(_key('text'), findsOneWidget);
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets(
    'a first failed shortcut save still requires review before Back',
    (tester) async {
      await mount(tester);
      typeBeforePaint(tester);
      files.nextFault = WorkspaceFault.denied;
      await saveKeys(tester);
      expect(editor.saving, isFalse);
      expect(editor.fault, WorkspaceFault.denied);
      final handled = await tester.binding.handlePopRoute();
      await tester.pumpAndSettle();
      expect((platformPops, pagePops), (0, 0));
      expect(handled, isTrue);
      expect(find.text('保存修改？'), findsOneWidget);
      await tester.tap(find.text('继续编辑'));
      await tester.pumpAndSettle();
      expect(work.current, same(editor));
      expect(editor.text.text, 'alpha!');
      expect(editor.dirty, isTrue);
      expect(find.text(WorkspaceFault.denied.message), findsOneWidget);
      expect(files.writes, 1);
      expect(files.data['a.txt'], 'alpha');
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets(
    'a same-frame Back from the first directory returns to root rather than exiting',
    (tester) async {
      await mount(tester, open: false);
      await tester.tap(_key('file.src'));
      expect(work.directory, 'src');
      expect(_key('file.src'), findsOneWidget);
      final handled = await tester.binding.handlePopRoute();
      await tester.pumpAndSettle();
      expect((platformPops, pagePops), (0, 0));
      expect(handled, isTrue);
      expect(work.directory, '');
      expect(_key('file.a.txt'), findsOneWidget);
      expect(files.reads, 0);
      expect(files.writes, 0);
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets(
    'a same-frame Back after Ctrl+F closes search rather than exiting',
    (tester) async {
      await mount(tester);
      await tester.sendKeyDownEvent(LogicalKeyboardKey.controlLeft);
      await tester.sendKeyEvent(LogicalKeyboardKey.keyF);
      await tester.sendKeyUpEvent(LogicalKeyboardKey.controlLeft);
      expect(_key('inFile.query'), findsNothing);
      final handled = await tester.binding.handlePopRoute();
      await tester.pumpAndSettle();
      expect((platformPops, pagePops), (0, 0));
      expect(handled, isTrue);
      expect(_key('inFile.query'), findsNothing);
      expect(_key('text'), findsOneWidget);
      expect(files.reads, 1);
      expect(files.writes, 0);
      expect(tester.takeException(), isNull);
    },
  );
}

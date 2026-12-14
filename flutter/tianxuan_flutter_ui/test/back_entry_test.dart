import 'dart:async';

import 'package:flutter/services.dart' show SystemChannels;
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:tianxuan_flutter_ui/tianxuan_flutter_ui.dart';

import 'support/memory_files.dart';

Finder _key(String name) => find.byKey(ValueKey('ide.' + name));

void main() {
  late MemoryFiles files;
  late WorkspaceController work;
  late int platformPops;
  late int pagePops;
  late GlobalKey<NavigatorState> nav;

  Future<void> home(
    WidgetTester tester,
    WorkspaceController owner, {
    VoidCallback? exit,
  }) async {
    await tester.pumpWidget(
      MaterialApp(
        navigatorKey: nav,
        home: IdeShell(controller: owner, onExit: exit),
      ),
    );
    await tester.pumpAndSettle();
  }

  Future<void> mount(
    WidgetTester tester, {
    bool pushed = false,
    VoidCallback? veto,
  }) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(1080, 720);
    nav = GlobalKey<NavigatorState>();
    platformPops = pagePops = 0;
    final messenger = tester.binding.defaultBinaryMessenger;
    messenger.setMockMethodCallHandler(SystemChannels.platform, (call) async {
      // Capture only the request. No platform action is ever forwarded.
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
    await work.open('a.txt');
    if (veto != null) {
      await tester.pumpWidget(
        MaterialApp(
          navigatorKey: nav,
          home: PopScope<Object?>(
            canPop: false,
            onPopInvokedWithResult: (popped, _) {
              if (!popped) veto();
            },
            child: IdeShell(controller: work),
          ),
        ),
      );
      await tester.pumpAndSettle();
    } else if (!pushed) {
      await home(tester, work);
    } else {
      await tester.pumpWidget(
        MaterialApp(
          navigatorKey: nav,
          home: const Scaffold(body: Text('previous page')),
        ),
      );
      unawaited(
        nav.currentState!
            .push(
              MaterialPageRoute<void>(
                builder: (_) => IdeShell(controller: work),
              ),
            )
            .then((_) {
              pagePops++;
            }),
      );
      await tester.pumpAndSettle();
    }
    expect(_key('text'), findsOneWidget);
  }

  Future<bool> back(WidgetTester tester) async {
    final handled = await tester.binding.handlePopRoute();
    await tester.pumpAndSettle();
    expect(tester.takeException(), isNull);
    return handled;
  }

  for (final pushed in [false, true]) {
    final name = pushed ? 'pushed route' : 'root route';
    testWidgets('clean $name still delegates Back once', (tester) async {
      await mount(tester, pushed: pushed);
      expect(await back(tester), pushed);
      expect((platformPops, pagePops), pushed ? (0, 1) : (1, 0));
      expect(
        find.text('previous page'),
        pushed ? findsOneWidget : findsNothing,
      );
      expect(find.text('保存修改？'), findsNothing);
      expect(files.writes, 0);
    });
  }

  for (final save in [false, true]) {
    final decision = save ? '保存并关闭' : '放弃修改';
    testWidgets('a pushed page leaves exactly once after explicit $decision', (
      tester,
    ) async {
      await mount(tester, pushed: true);
      work.current!.text.text = 'changed';
      expect(await back(tester), isTrue);
      expect((platformPops, pagePops), (0, 0));
      expect(find.text('保存修改？'), findsOneWidget);
      await tester.tap(find.text(decision));
      await tester.pumpAndSettle();
      expect((platformPops, pagePops), (0, 1));
      expect(find.text('previous page'), findsOneWidget);
      expect(work.tabs, isEmpty);
      expect(files.writes, save ? 1 : 0);
      expect(files.data['a.txt'], save ? 'changed' : 'alpha');
      expect(tester.takeException(), isNull);
    });
  }

  testWidgets('a clean editor cannot override another pop entry on the route', (
    tester,
  ) async {
    var vetoes = 0;
    await mount(tester, veto: () => vetoes++);
    expect(await back(tester), isTrue);
    expect(vetoes, 1);
    expect((platformPops, pagePops), (0, 0));
    expect(_key('text'), findsOneWidget);
    expect(files.writes, 0);
  });

  testWidgets(
    'adding and removing an explicit exit callback updates the current route',
    (tester) async {
      await mount(tester);
      var exits = 0;
      await home(tester, work, exit: () => exits++);
      expect(await back(tester), isTrue);
      expect(exits, 1);
      expect((platformPops, pagePops), (0, 0));
      await home(tester, work);
      expect(await back(tester), isFalse);
      expect(exits, 1);
      expect((platformPops, pagePops), (1, 0));
      expect(files.writes, 0);
    },
  );

  testWidgets(
    'an old dirty project cannot retain the new same-name page entry',
    (tester) async {
      await mount(tester);
      work.current!.text.text = 'original draft';
      await tester.pumpAndSettle();
      final replacement = WorkspaceController(
        project: work.project,
        files: MemoryFiles(),
      );
      addTearDown(replacement.dispose);
      await replacement.open('a.txt');
      await home(tester, replacement);
      work.current!.text.text = 'alpha';
      work.current!.text.text = 'late original edit';
      expect(await back(tester), isFalse);
      expect((platformPops, pagePops), (1, 0));
      expect(find.text('保存修改？'), findsNothing);
      expect(replacement.hasUnsaved, isFalse);
      expect(work.current!.text.text, 'late original edit');
      expect(files.writes, 0);
    },
  );

  testWidgets(
    'Back leaves a newly selected tool first and delegates the next clean Back',
    (tester) async {
      await mount(tester);
      await tester.tap(_key('panel.draft'));
      expect(await back(tester), isTrue);
      expect((platformPops, pagePops), (0, 0));
      expect(_key('text'), findsOneWidget);
      expect(await back(tester), isFalse);
      expect((platformPops, pagePops), (1, 0));
      expect(files.writes, 0);
    },
  );

  testWidgets(
    'returning to the base text synchronously releases the edit veto',
    (tester) async {
      await mount(tester, pushed: true);
      final editor = work.current!;
      editor.text.text = 'draft';
      await tester.pumpAndSettle();
      expect(work.hasUnsaved, isTrue);
      editor.text.text = 'alpha';
      expect(work.hasUnsaved, isFalse);
      expect(await back(tester), isTrue);
      expect((platformPops, pagePops), (0, 1));
      expect(find.text('保存修改？'), findsNothing);
      expect(files.writes, 0);
    },
  );
}

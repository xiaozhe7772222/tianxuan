import 'dart:async';
import 'dart:ui' show SemanticsAction;

import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:tianxuan_flutter_ui/tianxuan_flutter_ui.dart';

import 'support/memory_files.dart';

Finder _key(String name) => find.byKey(ValueKey('ide.' + name));

void _metric(String name, String value) {
  expect(
    find.descendant(
      of: find.byKey(ValueKey('runtime.' + name)),
      matching: find.text(value),
    ),
    findsOneWidget,
  );
}

class _Feed extends ValueNotifier<RuntimeEvidence?> {
  _Feed([super.value]);
  bool get connected => hasListeners;
  void repeatNotification() => notifyListeners();
}

RuntimeEvidence _rootReport({bool expired = false}) => RuntimeEvidence(
  preferredPrivilege: HostPrivilege.root,
  effectivePrivilege: HostPrivilege.root,
  privilegeStatus: PrivilegeStatus.active,
  reportedBackend: WorkspaceBackend.chroot,
  expired: expired,
  checks: const {
    RuntimeCapability.root: CapabilityState.passed,
    RuntimeCapability.chroot: CapabilityState.passed,
    RuntimeCapability.projectRead: CapabilityState.passed,
    RuntimeCapability.projectWrite: CapabilityState.denied,
    RuntimeCapability.pty: CapabilityState.unavailable,
  },
);

void main() {
  late MemoryFiles files;
  late WorkspaceController project;
  late _Feed feed;
  late int exits;
  late GlobalKey<NavigatorState> nav;

  void init(WidgetTester tester, {double width = 1080}) {
    files = MemoryFiles();
    project = WorkspaceController(project: '工作区', files: files);
    feed = _Feed();
    nav = GlobalKey<NavigatorState>();
    exits = 0;
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = Size(width, 720);
    addTearDown(() {
      project.dispose();
      feed.dispose();
      tester.view.resetDevicePixelRatio();
      tester.view.resetPhysicalSize();
      tester.view.resetViewInsets();
      tester.platformDispatcher.clearTextScaleFactorTestValue();
    });
  }

  Future<void> build(
    WidgetTester tester, {
    IdeRuntimeStatus? binding,
    WorkspaceController? replacement,
    IdeSurfaces surfaces = const IdeSurfaces(),
  }) async {
    await tester.pumpWidget(
      MaterialApp(
        navigatorKey: nav,
        home: IdeShell(
          controller: replacement ?? project,
          runtime: binding,
          surfaces: surfaces,
          onExit: () => exits++,
        ),
      ),
    );
    await tester.pumpAndSettle();
  }

  Future<void> press(WidgetTester tester, String name) async {
    await tester.tap(_key(name));
    await tester.pumpAndSettle();
  }

  testWidgets(
    'default status is inspectable, has no refresh action and preserves a dirty editor',
    (tester) async {
      init(tester, width: 320);
      await build(tester);
      await press(tester, 'file.a.txt');
      await tester.enterText(_key('text'), 'editing');
      project.current!.text.selection = const TextSelection.collapsed(
        offset: 3,
      );
      await tester.pumpAndSettle();
      final status = find.bySemanticsLabel('运行环境，尚未收到宿主检测结果');
      expect(status, findsOneWidget);
      expect(
        tester
            .getSemantics(status)
            .getSemanticsData()
            .hasAction(SemanticsAction.tap),
        isTrue,
      );
      expect(tester.getSize(_key('runtime')), const Size(48, 48));
      await press(tester, 'runtime');
      expect(_key('runtime.dialog'), findsOneWidget);
      expect(find.text('尚未收到宿主检测结果'), findsOneWidget);
      expect(_key('runtime.refresh'), findsNothing);
      expect(find.textContaining('Root'), findsNothing);
      await tester.sendKeyEvent(LogicalKeyboardKey.escape);
      await tester.pumpAndSettle();
      expect(_key('runtime.dialog'), findsNothing);
      expect(project.current!.text.text, 'editing');
      expect(project.current!.text.selection.baseOffset, 3);
      expect(project.hasUnsaved, isTrue);
      expect(files.writes, 0);
      expect(files.reads, 1);
      expect(exits, 0);
    },
  );

  testWidgets(
    'live host evidence separates preference, app authority, engine and denied writes',
    (tester) async {
      init(tester);
      final binding = IdeRuntimeStatus(owner: project, evidence: feed);
      feed.value = RuntimeEvidence(preferredPrivilege: HostPrivilege.root);
      await build(tester, binding: binding);
      expect(
        find.bySemanticsLabel('运行环境，首选权限 Root，生效权限 未检测，当前后端 未确认'),
        findsOneWidget,
      );
      await press(tester, 'runtime');
      _metric('preferred', 'Root');
      _metric('effective', '未检测');
      _metric('backend', '未确认');
      expect(_key('runtime.refresh'), findsNothing);
      feed.value = RuntimeEvidence(
        preferredPrivilege: HostPrivilege.root,
        effectivePrivilege: HostPrivilege.application,
        privilegeStatus: PrivilegeStatus.degraded,
        checks: const {RuntimeCapability.root: CapabilityState.denied},
      );
      await tester.pumpAndSettle();
      _metric('effective', '已降级 · 普通应用');
      _metric('root', '未获授权');
      _metric('proot', '未检测');
      await tester.binding.handlePopRoute();
      await tester.pumpAndSettle();
      expect(find.text('权限已降级'), findsOneWidget);
      expect(exits, 0);
      feed.value = _rootReport();
      await tester.pumpAndSettle();
      expect(find.text('后端 · chroot'), findsOneWidget);
      expect(find.textContaining('就绪'), findsNothing);
      await press(tester, 'runtime');
      _metric('backend', 'chroot');
      _metric('projectWrite', '未获授权');
      _metric('pty', '不可用');
      feed.value = _rootReport(expired: true);
      await tester.pumpAndSettle();
      _metric('effective', '结果已过期');
      _metric('backend', '结果已过期');
      expect(find.text('后端 · chroot'), findsNothing);
      await press(tester, 'runtime.close');
      expect(find.text('结果已过期'), findsOneWidget);
      feed.value = null;
      await tester.pumpAndSettle();
      expect(find.bySemanticsLabel('运行环境，尚未收到宿主检测结果'), findsOneWidget);
      expect(files.reads, 0);
      expect(files.writes, 0);
    },
  );

  testWidgets(
    'an explicit refresh request is single-flight even across closing and reopening',
    (tester) async {
      init(tester);
      final request = Completer<void>();
      var calls = 0;
      final binding = IdeRuntimeStatus(
        owner: project,
        evidence: feed,
        requestRefresh: () {
          calls++;
          return request.future;
        },
      );
      await build(tester, binding: binding);
      await press(tester, 'runtime');
      expect(calls, 0);
      await press(tester, 'runtime.refresh');
      expect(calls, 1);
      expect(find.text('正在请求更新…'), findsOneWidget);
      expect(
        tester.widget<IconButton>(_key('runtime.refresh')).onPressed,
        isNull,
      );
      await press(tester, 'runtime.close');
      await press(tester, 'runtime');
      expect(
        tester.widget<IconButton>(_key('runtime.refresh')).onPressed,
        isNull,
      );
      expect(calls, 1);
      request.complete();
      await tester.pumpAndSettle();
      expect(find.text('尚未收到新报告。'), findsOneWidget);
      expect(find.text('尚未收到宿主检测结果'), findsOneWidget);
      expect(find.text('已授权'), findsNothing);
      feed.value = RuntimeEvidence(privilegeStatus: PrivilegeStatus.checking);
      await tester.pumpAndSettle();
      expect(
        tester.widget<IconButton>(_key('runtime.refresh')).onPressed,
        isNull,
      );
      _metric('effective', '检测中');
      feed.value = _rootReport();
      await tester.pumpAndSettle();
      expect(
        tester.widget<IconButton>(_key('runtime.refresh')).onPressed,
        isNotNull,
      );
      _metric('effective', 'Root');
      expect(find.text('尚未收到新报告。'), findsNothing);
      expect(calls, 1);
    },
  );

  testWidgets('host failures stay private and do not replace newer evidence', (
    tester,
  ) async {
    init(tester);
    final delayed = Completer<void>();
    var calls = 0;
    feed.value = RuntimeEvidence(preferredPrivilege: HostPrivilege.root);
    await build(
      tester,
      binding: IdeRuntimeStatus(
        owner: project,
        evidence: feed,
        requestRefresh: () {
          if (++calls == 1) throw StateError('private host detail');
          return delayed.future;
        },
      ),
    );
    await press(tester, 'runtime');
    await press(tester, 'runtime.refresh');
    expect(find.text('无法请求更新。下方仍是上次报告。'), findsOneWidget);
    expect(find.textContaining('private'), findsNothing);
    _metric('effective', '未检测');
    await press(tester, 'runtime.refresh');
    feed.value = _rootReport();
    await tester.pumpAndSettle();
    delayed.completeError(StateError('another private detail'));
    await tester.pumpAndSettle();
    _metric('backend', 'chroot');
    expect(find.textContaining('无法请求更新'), findsNothing);
    expect(find.textContaining('private'), findsNothing);
    expect(tester.takeException(), isNull);
  });

  testWidgets(
    'same-name replacement cannot inherit another project report or refresh',
    (tester) async {
      init(tester);
      final delayed = Completer<void>();
      feed.value = _rootReport();
      final binding = IdeRuntimeStatus(
        owner: project,
        evidence: feed,
        requestRefresh: () => delayed.future,
      );
      await build(tester, binding: binding);
      expect(feed.connected, isTrue);
      await press(tester, 'runtime');
      await press(tester, 'runtime.refresh');
      final other = WorkspaceController(
        project: project.project,
        files: MemoryFiles(),
      );
      addTearDown(other.dispose);
      await build(tester, binding: binding, replacement: other);
      expect(_key('runtime.dialog'), findsNothing);
      expect(feed.connected, isFalse);
      await press(tester, 'runtime');
      expect(_key('runtime.refresh'), findsNothing);
      expect(find.text('尚未收到宿主检测结果'), findsOneWidget);
      delayed.completeError(StateError('late previous session'));
      feed.value = _rootReport();
      await tester.pumpAndSettle();
      expect(find.text('已授权'), findsNothing);
      expect(find.text('后端 · chroot'), findsNothing);
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets(
    'binding replacement detaches the old listener without popping a newer route',
    (tester) async {
      init(tester);
      final second = _Feed(_rootReport(expired: true));
      addTearDown(second.dispose);
      final a = IdeRuntimeStatus(owner: project, evidence: feed);
      final b = IdeRuntimeStatus(owner: project, evidence: second);
      await build(tester, binding: a);
      await press(tester, 'runtime');
      unawaited(
        nav.currentState!.push(
          MaterialPageRoute<void>(
            builder: (_) => const Scaffold(body: Text('newer host page')),
          ),
        ),
      );
      await tester.pumpAndSettle();
      await build(tester, binding: b);
      expect(find.text('newer host page'), findsOneWidget);
      expect(feed.connected, isFalse);
      expect(second.connected, isTrue);
      nav.currentState!.pop();
      await tester.pumpAndSettle();
      expect(_key('runtime.dialog'), findsNothing);
      expect(find.text('结果已过期'), findsOneWidget);
      await tester.pumpWidget(const SizedBox.shrink());
      expect(second.connected, isFalse);
      second.value = _rootReport();
      await tester.pump();
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets(
    'system back dismisses the inspector before browser history or exit',
    (tester) async {
      init(tester);
      var consumed = 0;
      await build(
        tester,
        surfaces: IdeSurfaces(
          browser: (_, session) => const Text('browser fixture'),
          browserBack: () {
            consumed++;
            return true;
          },
        ),
      );
      await press(tester, 'panel.browser');
      await press(tester, 'runtime');
      await tester.binding.handlePopRoute();
      await tester.pumpAndSettle();
      expect(consumed, 0);
      expect(find.text('browser fixture'), findsOneWidget);
      await tester.binding.handlePopRoute();
      await tester.pumpAndSettle();
      expect(consumed, 1);
      expect(exits, 0);
    },
  );

  testWidgets(
    'all tools, split widths and enlarged labels keep the inspector reachable',
    (tester) async {
      init(tester);
      feed.value = _rootReport();
      await project.open('a.txt');
      project.current!.text.text = 'unsaved';
      await build(
        tester,
        binding: IdeRuntimeStatus(owner: project, evidence: feed),
        surfaces: IdeSurfaces(
          terminal: (_, session) => const Text('terminal fixture'),
          browser: (_, session) => const Text('browser fixture'),
          chat: (_, session) => const Text('chat fixture'),
          diff: (_, session) => const Text('diff fixture'),
        ),
      );
      for (final width in [320, 599, 600, 839, 840, 959, 960, 1280]) {
        for (final scale in [1.0, 1.6]) {
          tester.view.physicalSize = Size(width.toDouble(), 720);
          tester.platformDispatcher.textScaleFactorTestValue = scale;
          await tester.pumpAndSettle();
          expect(
            tester.getSize(_key('runtime')).width,
            greaterThanOrEqualTo(48),
          );
          expect(_key('runtime').hitTestable(), findsOneWidget);
          expect(_key('find').hitTestable(), findsOneWidget);
          expect(_key('panel.browser').hitTestable(), findsOneWidget);
          await press(tester, 'runtime');
          _metric('projectWrite', '未获授权');
          expect(_key('runtime.close').hitTestable(), findsOneWidget);
          await press(tester, 'runtime.close');
          expect(tester.takeException(), isNull);
        }
      }
      expect(project.current!.text.text, 'unsaved');
      expect(files.reads, 1);
      expect(files.writes, 0);
    },
  );

  testWidgets(
    'rotate while open and scroll under a keyboard without mounting tools',
    (tester) async {
      init(tester);
      var built = 0;
      feed.value = _rootReport();
      await build(
        tester,
        binding: IdeRuntimeStatus(owner: project, evidence: feed),
        surfaces: IdeSurfaces(
          terminal: (_, session) {
            built++;
            return const SizedBox();
          },
        ),
      );
      await press(tester, 'runtime');
      tester.view.physicalSize = const Size(320, 720);
      tester.view.viewInsets = const FakeViewPadding(bottom: 540);
      tester.platformDispatcher.textScaleFactorTestValue = 2;
      await tester.pumpAndSettle();
      expect(_key('runtime.close').hitTestable(), findsOneWidget);
      await tester.drag(_key('runtime.scroll'), const Offset(0, -2200));
      await tester.pumpAndSettle();
      final scrollable = find
          .descendant(
            of: _key('runtime.scroll'),
            matching: find.byType(Scrollable),
          )
          .first;
      expect(
        tester.state<ScrollableState>(scrollable).position.pixels,
        greaterThan(0),
      );
      await press(tester, 'runtime.close');
      expect(_key('runtime.dialog'), findsNothing);
      expect(built, 0);
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets(
    'refresh after scrolling reveals a notice; duplicate notifications are not new reports',
    (tester) async {
      init(tester, width: 320);
      tester.view.physicalSize = const Size(320, 390);
      feed.value = _rootReport();
      await build(
        tester,
        binding: IdeRuntimeStatus(
          owner: project,
          evidence: feed,
          requestRefresh: () async => feed.repeatNotification(),
        ),
      );
      await press(tester, 'runtime');
      await tester.drag(_key('runtime.scroll'), const Offset(0, -1200));
      await tester.pumpAndSettle();
      final scrollable = find
          .descendant(
            of: _key('runtime.scroll'),
            matching: find.byType(Scrollable),
          )
          .first;
      final state = tester.state<ScrollableState>(scrollable);
      expect(state.position.pixels, greaterThan(0));
      await press(tester, 'runtime.refresh');
      expect(state.position.pixels, 0);
      expect(find.text('尚未收到新报告。下方仍是上次报告。').hitTestable(), findsOneWidget);
      feed.repeatNotification();
      await tester.pumpAndSettle();
      expect(find.text('尚未收到新报告。下方仍是上次报告。'), findsOneWidget);
      feed.value = _rootReport(expired: true);
      await tester.pumpAndSettle();
      expect(find.textContaining('上次报告'), findsNothing);
      _metric('backend', '结果已过期');
    },
  );

  testWidgets(
    'an update before first dialog frame is scoped to the current project',
    (tester) async {
      init(tester);
      feed.value = _rootReport();
      final binding = IdeRuntimeStatus(owner: project, evidence: feed);
      await build(tester, binding: binding);
      await tester.tap(_key('runtime'));
      final next = WorkspaceController(project: '新工作区', files: MemoryFiles());
      addTearDown(next.dispose);
      await build(tester, replacement: next);
      expect(find.text('新工作区'), findsOneWidget);
      expect(_key('runtime.dialog'), findsNothing);
      expect(feed.connected, isFalse);
      expect(tester.takeException(), isNull);
    },
  );
}

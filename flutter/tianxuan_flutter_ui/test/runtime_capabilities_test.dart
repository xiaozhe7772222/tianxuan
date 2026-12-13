import 'dart:ui' show SemanticsAction;

import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:tianxuan_flutter_ui/tianxuan_flutter_ui.dart';

Finder metric(String id) => find.byKey(ValueKey('runtime.' + id));

void main() {
  test('evidence takes a snapshot and never turns absence into denial', () {
    final checks = {RuntimeCapability.projectRead: CapabilityState.passed};
    final report = RuntimeEvidence(checks: checks);
    checks.clear();
    expect(
      report.stateOf(RuntimeCapability.projectRead),
      CapabilityState.passed,
    );
    expect(
      report.stateOf(RuntimeCapability.projectWrite),
      CapabilityState.notChecked,
    );
    expect(report.checks.clear, throwsUnsupportedError);
    expect(report.confirmedBackend, isNull);
    expect(report.confirmedPrivilege, isNull);
  });

  test(
    'neither an engine choice nor passing a different probe confirms a backend',
    () {
      for (final backend in WorkspaceBackend.values) {
        for (final state in CapabilityState.values) {
          final report = RuntimeEvidence(
            reportedBackend: backend,
            checks: {
              for (final engine in WorkspaceBackend.values)
                engine.probe: engine == backend
                    ? state
                    : CapabilityState.passed,
            },
          );
          expect(
            report.confirmedBackend,
            state == CapabilityState.passed ? backend : isNull,
          );
          expect(report.confirmedPrivilege, isNull);
        }
        expect(
          RuntimeEvidence(checks: {backend.probe: CapabilityState.passed})
              .confirmedBackend,
          isNull,
        );
      }
    },
  );

  test(
    'active or degraded elevated mode needs its own positive host evidence',
    () {
      for (final privilege in [HostPrivilege.root, HostPrivilege.shizuku]) {
        for (final mode in PrivilegeStatus.values) {
          for (final state in CapabilityState.values) {
            final report = RuntimeEvidence(
              privilegeStatus: mode,
              effectivePrivilege: privilege,
              checks: {
                RuntimeCapability.root: privilege == HostPrivilege.root
                    ? state
                    : CapabilityState.passed,
                RuntimeCapability.shizuku: privilege == HostPrivilege.shizuku
                    ? state
                    : CapabilityState.passed,
              },
            );
            final confirmed =
                (mode == PrivilegeStatus.active ||
                    mode == PrivilegeStatus.degraded) &&
                state == CapabilityState.passed;
            expect(report.confirmedPrivilege, confirmed ? privilege : isNull);
            expect(report.confirmedBackend, isNull);
          }
        }
      }
    },
  );

  Future<void> mount(
    WidgetTester tester,
    RuntimeEvidence? report, {
    double width = 840,
    double scale = 1,
  }) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = Size(width, 760);
    tester.platformDispatcher.textScaleFactorTestValue = scale;
    await tester.pumpWidget(
      MaterialApp(
        home: Scaffold(
          body: SingleChildScrollView(
            child: RuntimeCapabilitiesPanel(evidence: report),
          ),
        ),
      ),
    );
    await tester.pumpAndSettle();
  }

  void restore(WidgetTester tester) {
    addTearDown(() {
      tester.view.resetDevicePixelRatio();
      tester.view.resetPhysicalSize();
      tester.platformDispatcher.clearTextScaleFactorTestValue();
    });
  }

  void expectValue(String id, String value) {
    expect(
      find.descendant(of: metric(id), matching: find.text(value)),
      findsOneWidget,
    );
  }

  testWidgets('an unwired host makes no claims or permission affordances', (
    tester,
  ) async {
    restore(tester);
    await mount(tester, null);
    expect(find.text('尚未收到宿主检测结果'), findsOneWidget);
    expect(find.text('未获授权'), findsNothing);
    expect(find.text('已授权'), findsNothing);
    expect(find.text('检测中'), findsNothing);
    expect(find.textContaining('Root'), findsNothing);
    expect(find.byType(IconButton), findsNothing);
    expect(find.byType(TextButton), findsNothing);
    expect(find.byType(Switch), findsNothing);
    expect(metric('backend'), findsNothing);
    await mount(
      tester,
      RuntimeEvidence(preferredPrivilege: HostPrivilege.root),
    );
    expectValue('preferred', 'Root');
    expectValue('effective', '未检测');
    expectValue('backend', '未确认');
    for (final item in RuntimeCapability.values) {
      expectValue(item.name, '未检测');
    }
  });

  testWidgets(
    'an app root grant is not chroot, workspace or terminal readiness',
    (tester) async {
      restore(tester);
      await mount(
        tester,
        RuntimeEvidence(
          preferredPrivilege: HostPrivilege.root,
          effectivePrivilege: HostPrivilege.root,
          privilegeStatus: PrivilegeStatus.active,
          reportedBackend: WorkspaceBackend.chroot,
          checks: const {
            RuntimeCapability.root: CapabilityState.passed,
            RuntimeCapability.chroot: CapabilityState.failed,
            RuntimeCapability.projectRead: CapabilityState.passed,
            RuntimeCapability.projectWrite: CapabilityState.denied,
            RuntimeCapability.pty: CapabilityState.unavailable,
          },
        ),
      );
      expectValue('effective', 'Root');
      expectValue('root', '已授权');
      expectValue('chroot', '检测失败');
      expectValue('backend', '未确认');
      expectValue('projectRead', '可读取');
      expectValue('projectWrite', '未获授权');
      expectValue('pty', '不可用');
      expectValue('proot', '未检测');
      expect(find.textContaining('Docker'), findsNothing);
      expect(find.textContaining('GPU'), findsNothing);
    },
  );

  testWidgets(
    'explicit fallback to app authority does not invent a PRoot installation',
    (tester) async {
      restore(tester);
      await mount(
        tester,
        RuntimeEvidence(
          preferredPrivilege: HostPrivilege.root,
          effectivePrivilege: HostPrivilege.application,
          privilegeStatus: PrivilegeStatus.degraded,
          checks: const {
            RuntimeCapability.root: CapabilityState.denied,
            RuntimeCapability.projectRead: CapabilityState.passed,
          },
        ),
      );
      expectValue('preferred', 'Root');
      expectValue('effective', '已降级 · 普通应用');
      expectValue('root', '未获授权');
      expectValue('backend', '未确认');
      expectValue('proot', '未检测');
      expectValue('projectRead', '可读取');
      expectValue('projectWrite', '未检测');
      await mount(
        tester,
        RuntimeEvidence(
          effectivePrivilege: HostPrivilege.root,
          privilegeStatus: PrivilegeStatus.active,
          checks: const {RuntimeCapability.root: CapabilityState.denied},
        ),
      );
      expectValue('effective', '未确认');
      expectValue('root', '未获授权');
    },
  );

  testWidgets(
    'replacing host evidence invalidates positive claims even during a refresh',
    (tester) async {
      restore(tester);
      RuntimeEvidence report({bool expired = false}) => RuntimeEvidence(
        preferredPrivilege: HostPrivilege.shizuku,
        effectivePrivilege: HostPrivilege.shizuku,
        privilegeStatus: PrivilegeStatus.active,
        reportedBackend: WorkspaceBackend.chroot,
        checks: const {
          RuntimeCapability.shizuku: CapabilityState.passed,
          RuntimeCapability.chroot: CapabilityState.passed,
          RuntimeCapability.projectRead: CapabilityState.passed,
          RuntimeCapability.pty: CapabilityState.passed,
        },
        expired: expired,
        observedAt: DateTime.utc(2026, 5, 6, 10, 2),
      );
      await mount(tester, report());
      expectValue('effective', 'Shizuku');
      expectValue('backend', 'chroot');
      expectValue('pty', '可用');
      expect(find.text('记录时间 · 2026-05-06T10:02:00.000Z'), findsOneWidget);
      await mount(tester, report(expired: true));
      expectValue('effective', '结果已过期');
      expectValue('backend', '结果已过期');
      expectValue('projectRead', '已过期');
      expectValue('projectWrite', '未检测');
      expect(find.text('已授权'), findsNothing);
      expect(find.text('可用'), findsNothing);
      expect(find.text('可读取'), findsNothing);
      await mount(
        tester,
        RuntimeEvidence(
          privilegeStatus: PrivilegeStatus.checking,
          checks: const {RuntimeCapability.root: CapabilityState.checking},
        ),
      );
      expectValue('effective', '检测中');
      expectValue('root', '检测中');
      expectValue('chroot', '未检测');
      expectValue('backend', '未确认');
      expect(find.textContaining('记录时间'), findsNothing);
      await mount(tester, null);
      expect(metric('root'), findsNothing);
    },
  );

  testWidgets('metric semantics describe the exact result with no tap action', (
    tester,
  ) async {
    restore(tester);
    await mount(
      tester,
      RuntimeEvidence(
        privilegeStatus: PrivilegeStatus.failed,
        reportedBackend: WorkspaceBackend.proot,
        checks: const {
          RuntimeCapability.shizuku: CapabilityState.unavailable,
          RuntimeCapability.proot: CapabilityState.passed,
          RuntimeCapability.projectWrite: CapabilityState.expired,
        },
      ),
    );
    expectValue('effective', '检测失败');
    expectValue('backend', 'PRoot');
    for (final label in ['本应用的 Shizuku 授权，不可用', '当前后端，PRoot', '当前项目写入，已过期']) {
      final row = find.bySemanticsLabel(label);
      expect(row, findsOneWidget);
      expect(
        tester
            .getSemantics(row)
            .getSemanticsData()
            .hasAction(SemanticsAction.tap),
        isFalse,
      );
    }
  });

  testWidgets(
    'layout responds to local width and text scaling without losing rows',
    (tester) async {
      restore(tester);
      final report = RuntimeEvidence(
        preferredPrivilege: HostPrivilege.root,
        effectivePrivilege: HostPrivilege.application,
        privilegeStatus: PrivilegeStatus.degraded,
        checks: {
          for (final capability in RuntimeCapability.values)
            capability: CapabilityState.unavailable,
        },
      );
      for (final width in [320, 599, 600, 839, 840, 1280]) {
        for (final scale in [1.0, 1.6, 2.0]) {
          await mount(tester, report, width: width.toDouble(), scale: scale);
          for (final item in RuntimeCapability.values) {
            expectValue(item.name, '不可用');
          }
          if (scale == 1 && width == 840) {
            expect(
              tester.getTopLeft(metric('root')).dy,
              tester.getTopLeft(metric('shizuku')).dy,
            );
          }
          if (width == 320) {
            expect(
              tester.getTopLeft(metric('root')).dy,
              lessThan(tester.getTopLeft(metric('shizuku')).dy),
            );
          }
          expect(tester.takeException(), isNull);
        }
      }
    },
  );
}

// Copy into test/ of the pinned Flutter package for review only.
// The five rows are a test oracle, NOT a decoder, bridge, permission or feed.
import 'dart:convert';
import 'dart:io' show File;

import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:tianxuan_flutter_ui/tianxuan_flutter_ui.dart';

import 'support/memory_files.dart';

enum _Notice {
  unknown('unknown', '发行版标识：尚未确认'),
  expired('expired', '发行版标识：核对已过期'),
  revoked('revoked', '发行版标识：本项读取许可已撤回'),
  wrongSelection('wrong_selection', '发行版标识：当前目标与登记不符'),
  matched('matched', '发行版标识：与当前登记一致');

  const _Notice(this.code, this.label);
  final String code;
  final String label;
}

const _metricKeys = [
  'preferred',
  'effective',
  'backend',
  'root',
  'shizuku',
  'chroot',
  'proot',
  'projectRead',
  'projectWrite',
  'pty',
];

typedef _Scenario = ({
  String name,
  RuntimeEvidence? evidence,
  String badge,
  List<String>? metrics,
});

List<_Scenario> _scenarios() => [
  (name: 'no report', evidence: null, badge: '运行环境', metrics: null),
  (
    name: 'a backend name alone is not a passed check',
    evidence: RuntimeEvidence(reportedBackend: WorkspaceBackend.chroot),
    badge: '运行环境',
    metrics: const [
      '未提供',
      '未检测',
      '未确认',
      '未检测',
      '未检测',
      '未检测',
      '未检测',
      '未检测',
      '未检测',
      '未检测',
    ],
  ),
  (
    name: 'one pending capability remains pending',
    evidence: RuntimeEvidence(
      checks: const {RuntimeCapability.chroot: CapabilityState.checking},
    ),
    badge: '检测中',
    metrics: const [
      '未提供',
      '未检测',
      '未确认',
      '未检测',
      '未检测',
      '检测中',
      '未检测',
      '未检测',
      '未检测',
      '未检测',
    ],
  ),
  (
    name: 'a downgrade and split project rights are not a metadata result',
    evidence: RuntimeEvidence(
      preferredPrivilege: HostPrivilege.root,
      effectivePrivilege: HostPrivilege.application,
      privilegeStatus: PrivilegeStatus.degraded,
      checks: const {
        RuntimeCapability.root: CapabilityState.denied,
        RuntimeCapability.projectRead: CapabilityState.passed,
        RuntimeCapability.projectWrite: CapabilityState.denied,
        RuntimeCapability.pty: CapabilityState.unavailable,
      },
    ),
    badge: '权限已降级',
    metrics: const [
      'Root',
      '已降级 · 普通应用',
      '未确认',
      '未获授权',
      '未检测',
      '未检测',
      '未检测',
      '可读取',
      '未获授权',
      '不可用',
    ],
  ),
  (
    name: 'confirmed PRoot is not replaced by chroot',
    evidence: RuntimeEvidence(
      effectivePrivilege: HostPrivilege.application,
      privilegeStatus: PrivilegeStatus.active,
      reportedBackend: WorkspaceBackend.proot,
      checks: const {
        RuntimeCapability.proot: CapabilityState.passed,
        RuntimeCapability.chroot: CapabilityState.denied,
      },
    ),
    badge: '后端 · PRoot',
    metrics: const [
      '未提供',
      '普通应用',
      'PRoot',
      '未检测',
      '未检测',
      '未获授权',
      '可用',
      '未检测',
      '未检测',
      '未检测',
    ],
  ),
  for (final expired in [false, true])
    (
      name: expired
          ? 'expired checks stay expired'
          : 'independent checks remain independent',
      evidence: RuntimeEvidence(
        preferredPrivilege: HostPrivilege.root,
        effectivePrivilege: HostPrivilege.root,
        privilegeStatus: PrivilegeStatus.active,
        reportedBackend: WorkspaceBackend.chroot,
        expired: expired,
        checks: const {
          RuntimeCapability.root: CapabilityState.passed,
          RuntimeCapability.chroot: CapabilityState.passed,
          RuntimeCapability.projectWrite: CapabilityState.denied,
        },
      ),
      badge: expired ? '结果已过期' : '后端 · chroot',
      metrics: expired
          ? const [
              'Root',
              '结果已过期',
              '结果已过期',
              '已过期',
              '未检测',
              '已过期',
              '未检测',
              '未检测',
              '已过期',
              '未检测',
            ]
          : const [
              'Root',
              'Root',
              'chroot',
              '已授权',
              '未检测',
              '可用',
              '未检测',
              '未检测',
              '未获授权',
              '未检测',
            ],
    ),
];

Finder _key(String name) => find.byKey(ValueKey(name));

void _inspect(_Scenario row) {
  final metrics = row.metrics;
  expect(_key('ide.runtime.refresh'), findsNothing);
  if (metrics == null) {
    expect(find.text('尚未收到宿主检测结果'), findsOneWidget);
    for (final key in _metricKeys) {
      expect(_key('runtime.' + key), findsNothing);
    }
    return;
  }
  expect(metrics, hasLength(_metricKeys.length));
  for (var i = 0; i < metrics.length; i++) {
    expect(
      find.descendant(
        of: _key('runtime.' + _metricKeys[i]),
        matching: find.text(metrics[i]),
      ),
      findsOneWidget,
      reason: _metricKeys[i],
    );
  }
}

void main() {
  test(
    'the fixed five-row Rust corpus has exactly the scoped Dart vocabulary',
    () {
      final rows = _Notice.values
          .map(
            (notice) =>
                jsonEncode({
                  'scope': 'read_registered_os_release_id',
                  'state': notice.code,
                }) +
                '\n',
          )
          .join();
      expect(
        File('test/fixtures/registered-id-presentation.ndjson')
            .readAsStringSync(),
        rows,
      );
      expect(_Notice.values.map((n) => n.label).toSet(), hasLength(5));
      expect(_metricKeys.skip(3), RuntimeCapability.values.map((c) => c.name));
    },
  );

  for (final row in _scenarios()) {
    testWidgets('isolated metadata: ' + row.name, (tester) async {
      final files = MemoryFiles();
      final project = WorkspaceController(project: '合成工作区', files: files);
      final feed = ValueNotifier<RuntimeEvidence?>(row.evidence);
      final notice = ValueNotifier(_Notice.unknown);
      var notifications = 0;
      feed.addListener(() => notifications++);
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(1080, 800);
      addTearDown(() {
        tester.view.resetDevicePixelRatio();
        tester.view.resetPhysicalSize();
        notice.dispose();
        feed.dispose();
        project.dispose();
      });
      await tester.pumpWidget(
        MaterialApp(
          home: Material(
            child: Column(
              children: [
                ValueListenableBuilder<_Notice>(
                  valueListenable: notice,
                  builder: (_, current, _) => Semantics(
                    liveRegion: true,
                    label: current.label,
                    excludeSemantics: true,
                    child: Text(current.label),
                  ),
                ),
                Expanded(
                  child: IdeShell(
                    controller: project,
                    runtime: row.evidence == null
                        ? null
                        : IdeRuntimeStatus(owner: project, evidence: feed),
                  ),
                ),
              ],
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();
      final metrics = row.metrics;
      final semantics = metrics == null
          ? '运行环境，尚未收到宿主检测结果'
          : '运行环境，首选权限 ' +
                metrics[0] +
                '，生效权限 ' +
                metrics[1] +
                '，当前后端 ' +
                metrics[2];

      // Every non-match follows a match. Old text must leave the test surface.
      for (final value in const [
        _Notice.matched,
        _Notice.expired,
        _Notice.matched,
        _Notice.revoked,
        _Notice.matched,
        _Notice.wrongSelection,
        _Notice.matched,
        _Notice.unknown,
      ]) {
        notice.value = value;
        await tester.pumpAndSettle();
        expect(find.bySemanticsLabel(value.label), findsOneWidget);
        for (final item in _Notice.values) {
          expect(
            find.text(item.label),
            item == value ? findsOneWidget : findsNothing,
          );
        }
        expect(find.bySemanticsLabel(semantics), findsOneWidget);
        expect(
          find.descendant(
            of: _key('ide.runtime'),
            matching: find.text(row.badge),
          ),
          findsOneWidget,
        );
        await tester.tap(_key('ide.runtime'));
        await tester.pumpAndSettle();
        _inspect(row);
        await tester.tap(_key('ide.runtime.close'));
        await tester.pumpAndSettle();
        expect(feed.value, same(row.evidence));
        expect(notifications, 0);
        expect(files.reads, 0);
        expect(files.writes, 0);
        expect(tester.takeException(), isNull);
      }
    });
  }
}

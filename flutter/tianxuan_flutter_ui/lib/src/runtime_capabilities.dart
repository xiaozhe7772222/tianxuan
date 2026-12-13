import 'package:material_ui/material_ui.dart';

/// Android process authority, not a choice of Linux filesystem or backend.
enum HostPrivilege {
  application('普通应用'),
  shizuku('Shizuku'),
  root('Root');

  const HostPrivilege(this.label);
  final String label;
}

enum PrivilegeStatus {
  notChecked,
  checking,
  active,
  degraded,
  unavailable,
  failed,
}

/// Only explicit host results can identify a selected execution backend.
/// A manual guest SSH connection is not a project execution backend.
enum WorkspaceBackend {
  chroot('chroot', RuntimeCapability.chroot),
  proot('PRoot', RuntimeCapability.proot);

  const WorkspaceBackend(this.label, this.probe);
  final String label;
  final RuntimeCapability probe;
}

enum RuntimeCapability {
  root('本应用的 Root 授权', '已授权'),
  shizuku('本应用的 Shizuku 授权', '已授权'),
  chroot('chroot 环境', '可用'),
  proot('PRoot 环境', '可用'),
  projectRead('当前项目读取', '可读取'),
  projectWrite('当前项目写入', '可写入'),
  pty('交互终端 PTY', '可用');

  const RuntimeCapability(this.label, this.positiveLabel);
  final String label;
  final String positiveLabel;
}

enum CapabilityState {
  notChecked('未检测'),
  checking('检测中'),
  passed('通过'),
  denied('未获授权'),
  unavailable('不可用'),
  failed('检测失败'),
  expired('已过期');

  const CapabilityState(this.label);
  final String label;
}

/// A point-in-time snapshot supplied by the trusted host for the current
/// project. The host owns freshness, scope, validity, and event ordering.
/// Never construct it from a device model, a preference or a cached grant.
/// The input cannot carry command text, exception details, or credentials.
@immutable
final class RuntimeEvidence {
  RuntimeEvidence({
    this.preferredPrivilege,
    this.effectivePrivilege,
    this.privilegeStatus = PrivilegeStatus.notChecked,
    this.reportedBackend,
    this.observedAt,
    this.expired = false,
    Map<RuntimeCapability, CapabilityState> checks = const {},
  }) : checks = Map.unmodifiable(checks);

  final HostPrivilege? preferredPrivilege;
  final HostPrivilege? effectivePrivilege;
  final PrivilegeStatus privilegeStatus;
  final WorkspaceBackend? reportedBackend;
  final DateTime? observedAt;
  final bool expired;
  final Map<RuntimeCapability, CapabilityState> checks;

  /// A missing observation is not a denial or a fallback.
  CapabilityState stateOf(RuntimeCapability capability) {
    final state = checks[capability] ?? CapabilityState.notChecked;
    return expired && state != CapabilityState.notChecked
        ? CapabilityState.expired
        : state;
  }

  /// Display guard only; this value is never permission to perform an action.
  HostPrivilege? get confirmedPrivilege {
    if (expired ||
        (privilegeStatus != PrivilegeStatus.active &&
            privilegeStatus != PrivilegeStatus.degraded))
      return null;
    return switch (effectivePrivilege) {
      HostPrivilege.root
          when stateOf(RuntimeCapability.root) == CapabilityState.passed =>
        HostPrivilege.root,
      HostPrivilege.shizuku
          when stateOf(RuntimeCapability.shizuku) == CapabilityState.passed =>
        HostPrivilege.shizuku,
      HostPrivilege.application => HostPrivilege.application,
      _ => null,
    };
  }

  /// Passing a probe alone does not select an engine. An engine result does
  /// not imply project access, a working PTY, or Android root privileges.
  WorkspaceBackend? get confirmedBackend {
    final engine = reportedBackend;
    if (engine == null || stateOf(engine.probe) != CapabilityState.passed) {
      return null;
    }
    return engine;
  }

  /// Reused by both the standalone panel and the workbench accessibility label.
  String get effectivePrivilegeLabel {
    if (expired) return '结果已过期';
    final effective = confirmedPrivilege;
    return switch (privilegeStatus) {
      PrivilegeStatus.notChecked => '未检测',
      PrivilegeStatus.checking => '检测中',
      PrivilegeStatus.unavailable => '不可用',
      PrivilegeStatus.failed => '检测失败',
      PrivilegeStatus.active => effective?.label ?? '未确认',
      PrivilegeStatus.degraded => '已降级 · ' + (effective?.label ?? '未确认'),
    };
  }

  String get backendLabel =>
      expired ? '结果已过期' : confirmedBackend?.label ?? '未确认';
}

const _ink = Color(0xff23262b);
const _muted = Color(0xff5e6571);
const _border = Color(0xffe4e6ea);
const _positive = Color(0xff12613a);
const _warning = Color(0xff85400c);
const _accent = Color(0xff275483);

/// Read-only and safe to embed in a host's scrollable settings or first-run
/// screen. It starts no probes and never installs, requests, or changes anything.
class RuntimeCapabilitiesPanel extends StatelessWidget {
  const RuntimeCapabilitiesPanel({super.key, this.evidence});
  final RuntimeEvidence? evidence;

  @override
  Widget build(BuildContext context) {
    final report = evidence;
    final observed = report?.observedAt;
    return DecoratedBox(
      decoration: BoxDecoration(
        color: Colors.white,
        border: Border.all(color: _border),
        borderRadius: BorderRadius.circular(16),
      ),
      child: Padding(
        padding: const EdgeInsets.all(16),
        child: DefaultTextStyle.merge(
          style: const TextStyle(fontSize: 14, color: _ink, height: 1.4),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Semantics(
                header: true,
                child: const Text(
                  '运行环境 · 只读',
                  style: TextStyle(fontSize: 16, fontWeight: FontWeight.w600),
                ),
              ),
              const SizedBox(height: 6),
              Semantics(
                liveRegion: true,
                child: Text(
                  report == null
                      ? '尚未收到宿主检测结果'
                      : report.expired
                      ? '上次结果已过期，当前状态未确认。'
                      : '以下为宿主报告。应用授权、运行后端和项目权限分别确认。',
                  style: TextStyle(
                    color: report?.expired == true ? _warning : _muted,
                  ),
                ),
              ),
              if (report != null) ...[
                if (observed != null)
                  Padding(
                    padding: const EdgeInsets.only(top: 4),
                    child: Text(
                      '记录时间 · ' + observed.toUtc().toIso8601String(),
                      style: const TextStyle(fontSize: 12, color: _muted),
                    ),
                  ),
                const SizedBox(height: 12),
                DecoratedBox(
                  decoration: BoxDecoration(
                    color: const Color(0xfff7f8fa),
                    borderRadius: BorderRadius.circular(10),
                  ),
                  child: Padding(
                    padding: const EdgeInsets.symmetric(
                      horizontal: 12,
                      vertical: 4,
                    ),
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.stretch,
                      children: [
                        _Metric(
                          'preferred',
                          '首选权限',
                          report.preferredPrivilege?.label ?? '未提供',
                        ),
                        _Metric(
                          'effective',
                          '生效权限',
                          report.effectivePrivilegeLabel,
                        ),
                        _Metric('backend', '当前后端', report.backendLabel),
                      ],
                    ),
                  ),
                ),
                const SizedBox(height: 8),
                LayoutBuilder(
                  builder: (context, bounds) {
                    final scale =
                        MediaQuery.textScalerOf(context).scale(14) / 14;
                    final columns = bounds.maxWidth >= 620 * scale ? 2 : 1;
                    final width =
                        (bounds.maxWidth - 24 * (columns - 1)) / columns;
                    return Wrap(
                      spacing: 24,
                      children: [
                        for (final capability in RuntimeCapability.values)
                          SizedBox(
                            width: width,
                            child: _Metric.forCapability(
                              capability,
                              report.stateOf(capability),
                            ),
                          ),
                      ],
                    );
                  },
                ),
              ],
              const SizedBox(height: 10),
              const Text(
                '此处不会申请授权、安装环境或修改设置。',
                style: TextStyle(color: _muted, fontSize: 12),
              ),
            ],
          ),
        ),
      ),
    );
  }
}

class _Metric extends StatelessWidget {
  const _Metric(this.id, this.name, this.value, {this.color = _ink});

  factory _Metric.forCapability(
    RuntimeCapability capability,
    CapabilityState state,
  ) {
    final color = switch (state) {
      CapabilityState.passed => _positive,
      CapabilityState.checking => _accent,
      CapabilityState.denied ||
      CapabilityState.unavailable ||
      CapabilityState.failed ||
      CapabilityState.expired => _warning,
      CapabilityState.notChecked => _muted,
    };
    return _Metric(
      capability.name,
      capability.label,
      state == CapabilityState.passed ? capability.positiveLabel : state.label,
      color: color,
    );
  }

  final String id;
  final String name;
  final String value;
  final Color color;

  @override
  Widget build(BuildContext context) {
    final label = Text(name);
    final status = Text(
      value,
      style: TextStyle(fontWeight: FontWeight.w600, color: color),
    );
    return Semantics(
      key: ValueKey('runtime.' + id),
      container: true,
      excludeSemantics: true,
      label: name + '，' + value,
      child: Padding(
        padding: const EdgeInsets.symmetric(vertical: 9),
        child: LayoutBuilder(
          builder: (context, bounds) {
            if (bounds.maxWidth <
                MediaQuery.textScalerOf(context).scale(14) * 18.5) {
              return Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [label, const SizedBox(height: 2), status],
              );
            }
            return Row(
              mainAxisAlignment: MainAxisAlignment.spaceBetween,
              children: [
                Expanded(child: label),
                const SizedBox(width: 10),
                status,
              ],
            );
          },
        ),
      ),
    );
  }
}

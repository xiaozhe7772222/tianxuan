part of 'ide_shell.dart';

/// Bind one long-lived host source to the exact registered workspace. A project
/// name is not an identity. Use a new binding when changing authority or owner.
///
/// [requestRefresh], if present, must only request a read-only status update.
/// Its completion is NOT a result: only [evidence] can update the display.
/// Never use this hook to grant access, start a process, or install a backend.
@immutable
final class IdeRuntimeStatus {
  const IdeRuntimeStatus({
    required this.owner,
    required this.evidence,
    this.requestRefresh,
  });

  final WorkspaceController owner;
  final ValueListenable<RuntimeEvidence?> evidence;
  final Future<void> Function()? requestRefresh;
}

enum _Request { idle, pending, noUpdate, failed }

/// One monitor per workbench binding, not per dialog. Closing and reopening
/// the inspector cannot launch a duplicate outstanding request.
class _RuntimeMonitor extends ChangeNotifier {
  _RuntimeMonitor(this.source) : _report = source?.evidence.value {
    source?.evidence.addListener(_updated);
  }

  final IdeRuntimeStatus? source;
  bool _attached = true;
  int _generation = 0;
  _Request _request = _Request.idle;
  RuntimeEvidence? _report;
  RuntimeEvidence? get report => _attached ? _report : null;
  bool get hasRefresh => _attached && source?.requestRefresh != null;
  bool get pending => _request == _Request.pending;

  bool get checking {
    final data = report;
    if (data == null || data.expired) return false;
    return data.privilegeStatus == PrivilegeStatus.checking ||
        data.checks.containsValue(CapabilityState.checking);
  }

  bool get canRefresh => hasRefresh && !pending && !checking;

  String? get notice {
    if (pending) return '正在请求更新…';
    if (_request == _Request.idle) return null;
    final prefix = _request == _Request.failed ? '无法请求更新。' : '尚未收到新报告。';
    return report == null ? prefix : prefix + '下方仍是上次报告。';
  }

  void _updated() {
    if (!_attached) return;
    final latest = source?.evidence.value;
    if (identical(_report, latest)) return;
    _report = latest;
    _generation++;
    if (!pending) _request = _Request.idle;
    notifyListeners();
  }

  Future<void> refresh() async {
    if (!canRefresh) return;
    final start = _generation;
    _request = _Request.pending;
    notifyListeners();
    if (!_attached) return;
    var outcome = _Request.noUpdate;
    try {
      await source!.requestRefresh!();
    } catch (_) {
      // Never expose arbitrary exception messages from the platform.
      outcome = _Request.failed;
    }
    if (!_attached) return;
    _request = start == _generation ? outcome : _Request.idle;
    notifyListeners();
  }

  @override
  void dispose() {
    _attached = false;
    source?.evidence.removeListener(_updated);
    super.dispose();
  }
}

class _RuntimeButton extends StatelessWidget {
  const _RuntimeButton({
    required this.monitor,
    required this.label,
    required this.onPressed,
  });
  final _RuntimeMonitor monitor;
  final bool label;
  final VoidCallback onPressed;

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: monitor,
      builder: (context, _) {
        final data = monitor.report;
        final expired = data?.expired == true;
        final degraded = data?.privilegeStatus == PrivilegeStatus.degraded;
        final engine = data?.confirmedBackend;
        final String caption;
        final IconData icon;
        if (expired) {
          caption = '结果已过期';
          icon = Icons.history_rounded;
        } else if (monitor.checking) {
          caption = '检测中';
          icon = Icons.hourglass_top_rounded;
        } else if (degraded) {
          caption = '权限已降级';
          icon = Icons.warning_amber_rounded;
        } else if (engine != null) {
          // No blanket "ready" state: PTY and project permissions are distinct.
          caption = '后端 · ' + engine.label;
          icon = Icons.dns_outlined;
        } else {
          caption = '运行环境';
          icon = Icons.info_outline_rounded;
        }
        final description = data == null
            ? '运行环境，尚未收到宿主检测结果'
            : '运行环境，首选权限 ' +
                  (data.preferredPrivilege?.label ?? '未提供') +
                  '，生效权限 ' +
                  data.effectivePrivilegeLabel +
                  '，当前后端 ' +
                  data.backendLabel;
        final color = expired || degraded ? const Color(0xff85400c) : _muted;
        return Semantics(
          button: true,
          label: description,
          onTap: onPressed,
          excludeSemantics: true,
          child: Tooltip(
            message: description,
            child: InkWell(
              key: const ValueKey('ide.runtime'),
              onTap: onPressed,
              borderRadius: BorderRadius.circular(9),
              child: SizedBox(
                width: label ? 142 : 48,
                height: 48,
                child: Row(
                  mainAxisAlignment: MainAxisAlignment.center,
                  children: [
                    Icon(icon, size: 20, color: color),
                    if (label) ...[
                      const SizedBox(width: 7),
                      Flexible(
                        child: Text(
                          caption,
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: TextStyle(
                            fontSize: 13,
                            fontWeight: FontWeight.w500,
                            color: color,
                          ),
                        ),
                      ),
                    ],
                  ],
                ),
              ),
            ),
          ),
        );
      },
    );
  }
}

class _RuntimeInspector extends StatefulWidget {
  const _RuntimeInspector({required this.monitor, required this.project});
  final _RuntimeMonitor monitor;
  final String project;

  @override
  State<_RuntimeInspector> createState() => _RuntimeInspectorState();
}

class _RuntimeInspectorState extends State<_RuntimeInspector> {
  final _scroll = ScrollController();

  @override
  void dispose() {
    _scroll.dispose();
    super.dispose();
  }

  void _refresh() {
    // The request notice is above the report; reveal it on short IME windows.
    if (_scroll.hasClients) _scroll.jumpTo(0);
    unawaited(widget.monitor.refresh());
  }

  @override
  Widget build(BuildContext context) {
    final monitor = widget.monitor;
    if (!monitor._attached) return const SizedBox.shrink();
    return Dialog(
      key: const ValueKey('ide.runtime.dialog'),
      insetPadding: const EdgeInsets.symmetric(horizontal: 12, vertical: 8),
      backgroundColor: _side,
      clipBehavior: Clip.antiAlias,
      shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(16)),
      constraints: const BoxConstraints(maxWidth: 768),
      child: ListenableBuilder(
        listenable: monitor,
        builder: (context, _) {
          if (!monitor._attached) return const SizedBox.shrink();
          final notice = monitor.notice;
          return Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              Padding(
                padding: const EdgeInsets.only(left: 16, right: 4),
                child: Row(
                  children: [
                    const Icon(
                      Icons.folder_open_rounded,
                      size: 19,
                      color: _accent,
                    ),
                    const SizedBox(width: 8),
                    Expanded(
                      child: Text(
                        widget.project,
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: const TextStyle(
                          fontWeight: FontWeight.w600,
                          fontSize: 14,
                          color: _ink,
                        ),
                      ),
                    ),
                    if (monitor.hasRefresh)
                      IconButton(
                        key: const ValueKey('ide.runtime.refresh'),
                        tooltip: monitor.pending
                            ? '正在请求更新'
                            : monitor.checking
                            ? '宿主正在检测'
                            : '请求更新运行报告',
                        onPressed: monitor.canRefresh ? _refresh : null,
                        icon: const Icon(Icons.refresh_rounded),
                      ),
                    IconButton(
                      key: const ValueKey('ide.runtime.close'),
                      tooltip: '关闭运行环境',
                      onPressed: () {
                        if (ModalRoute.of(context)?.isCurrent == true) {
                          Navigator.of(context).pop();
                        }
                      },
                      icon: const Icon(Icons.close_rounded),
                    ),
                  ],
                ),
              ),
              Flexible(
                child: SingleChildScrollView(
                  key: const ValueKey('ide.runtime.scroll'),
                  controller: _scroll,
                  padding: const EdgeInsets.fromLTRB(10, 0, 10, 10),
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.stretch,
                    children: [
                      if (notice != null)
                        Semantics(
                          liveRegion: true,
                          child: Padding(
                            padding: const EdgeInsets.fromLTRB(8, 0, 8, 8),
                            child: Text(
                              notice,
                              style: TextStyle(
                                color: monitor.pending
                                    ? _muted
                                    : const Color(0xff85400c),
                                fontSize: 13,
                              ),
                            ),
                          ),
                        ),
                      RuntimeCapabilitiesPanel(evidence: monitor.report),
                    ],
                  ),
                ),
              ),
            ],
          );
        },
      ),
    );
  }
}

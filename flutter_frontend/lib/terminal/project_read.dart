import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

abstract interface class ProjectSnapshot {
  String get projectId;
}

abstract interface class ProjectSource<T extends ProjectSnapshot> {
  Future<T> read(String projectId);
}

/// Only a display string. Never reinterpret it as a host path.
String visibleText(String value) => value.replaceAllMapped(
  RegExp(r'[\x00-\x1f\x7f-\x9f\u061c\u200e\u200f\u2028-\u202e\u2066-\u2069]'),
  (match) => '\\u${match[0]!.codeUnitAt(0).toRadixString(16).padLeft(4, '0')}',
);

Future<Map<Object?, Object?>> readProject(
  MethodChannel channel,
  String method,
  String projectId,
) async {
  final raw = await channel.invokeMethod<Object?>(method, <String, Object>{
    'v': 1,
    'projectId': projectId,
  });
  if (raw is! Map<Object?, Object?> ||
      raw['v'] is! int ||
      raw['v'] != 1 ||
      raw['projectId'] != projectId) {
    throw const FormatException();
  }
  return raw;
}

String _message(Object? error) {
  if (error is MissingPluginException) return '当前版本未连接本机服务';
  if (error is TimeoutException) return '读取超时，请重试';
  if (error is FormatException) return '返回的数据与当前项目不匹配';
  if (error is PlatformException) {
    return switch (error.code) {
      'not_repository' => '当前项目不是 Git 仓库',
      'stale' => '项目或会话已改变，请重新选择',
      'no_session' => '请先在原工作台打开这个项目的本机终端',
      'screen_limit' => '当前屏幕过大，请缩小原终端窗口后重试',
      'inactive' => '请返回前台后重试',
      _ => '暂时无法读取，请重试',
    };
  }
  return '暂时无法读取，请重试';
}

/// FutureBuilder normally preserves data while reconnecting. Each read has a
/// fresh key and only a settled, visible and matching result may be displayed.
class ProjectReadFrame<T extends ProjectSnapshot> extends StatefulWidget {
  const ProjectReadFrame({
    super.key,
    required this.projectId,
    required this.source,
    required this.builder,
    required this.title,
    required this.icon,
    this.prompt,
    this.projectName,
  });

  final String? projectId;
  final String? projectName;
  final ProjectSource<T> source;
  final Widget Function(BuildContext, T) builder;
  final String title;
  final IconData icon;
  final String? prompt;

  @override
  State<ProjectReadFrame<T>> createState() => _ProjectReadFrameState<T>();
}

class _ProjectReadFrameState<T extends ProjectSnapshot>
    extends State<ProjectReadFrame<T>>
    with WidgetsBindingObserver {
  Future<T>? _request;
  bool _shown = false;
  bool _accepted = false;
  bool _front = true;

  @override
  void initState() {
    super.initState();
    final state = WidgetsBinding.instance.lifecycleState;
    _front = state == null || state == AppLifecycleState.resumed;
    WidgetsBinding.instance.addObserver(this);
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    final shown = TickerMode.valuesOf(context).enabled;
    if (shown == _shown) return;
    _shown = shown;
    _reset();
  }

  @override
  void didUpdateWidget(ProjectReadFrame<T> oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.projectId != widget.projectId ||
        oldWidget.source != widget.source) {
      _reset();
    }
  }

  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    final front = state == AppLifecycleState.resumed;
    if (front == _front) return;
    setState(() {
      _front = front;
      _reset();
    });
  }

  @override
  void dispose() {
    WidgetsBinding.instance.removeObserver(this);
    super.dispose();
  }

  void _reset() {
    _request = null;
    _accepted = false;
  }

  void _refresh() => setState(() {
    _request = null;
    _accepted = true;
  });

  @override
  Widget build(BuildContext context) {
    if (!_front || !_shown) return const SizedBox.shrink();
    final id = widget.projectId;
    final name = widget.projectName;
    if (id == null || id.isEmpty) {
      return _Notice(icon: widget.icon, message: '请先在工作区选择一个项目');
    }
    if (widget.prompt != null && !_accepted) {
      return _Notice(
        icon: widget.icon,
        message: widget.prompt!,
        action: _refresh,
        button: '查看当前屏',
      );
    }
    _request ??= Future<T>.sync(() => widget.source.read(id))
        .timeout(const Duration(seconds: 20));
    return FutureBuilder<T>(
      key: ObjectKey(_request),
      future: _request,
      builder: (context, snapshot) {
        if (snapshot.connectionState != ConnectionState.done) {
          return const Center(child: CircularProgressIndicator());
        }
        final data = snapshot.data;
        if (data == null || data.projectId != id) {
          return _Notice(
            icon: widget.icon,
            message: _message(snapshot.error ?? const FormatException()),
            action: _refresh,
            button: '重试',
          );
        }
        return Column(
          children: [
            Padding(
              padding: const EdgeInsetsDirectional.only(start: 12),
              child: Row(
                children: [
                  Icon(
                    widget.icon,
                    size: 18,
                    color: Theme.of(context).colorScheme.primary,
                  ),
                  const SizedBox(width: 8),
                  Expanded(
                    child: Text(
                      name == null || name.isEmpty
                          ? widget.title
                          : '${widget.title} · ${visibleText(name)}',
                      style: Theme.of(context).textTheme.titleSmall,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                    ),
                  ),
                  if (widget.prompt != null)
                    IconButton(
                      tooltip: '隐藏快照',
                      icon: const Icon(Icons.visibility_off_outlined, size: 19),
                      onPressed: () => setState(_reset),
                    ),
                  IconButton(
                    tooltip: '刷新',
                    icon: const Icon(Icons.refresh_rounded, size: 20),
                    onPressed: _refresh,
                  ),
                ],
              ),
            ),
            Expanded(child: widget.builder(context, data)),
          ],
        );
      },
    );
  }
}

class _Notice extends StatelessWidget {
  const _Notice({
    required this.icon,
    required this.message,
    this.action,
    this.button,
  });
  final IconData icon;
  final String message;
  final VoidCallback? action;
  final String? button;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    return Center(
      child: SingleChildScrollView(
        primary: false,
        padding: const EdgeInsets.all(16),
        child: ConstrainedBox(
          constraints: const BoxConstraints(maxWidth: 390),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              Icon(icon, size: 28, color: theme.colorScheme.primary),
              const SizedBox(height: 12),
              Text(
                message,
                textAlign: TextAlign.center,
                style: theme.textTheme.bodyMedium,
              ),
              if (action != null) ...[
                const SizedBox(height: 12),
                FilledButton.tonal(onPressed: action, child: Text(button!)),
              ],
            ],
          ),
        ),
      ),
    );
  }
}

import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter/gestures.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import 'browser_bridge.dart';

/// Removing the AndroidView releases only the native display lease, never the runtime tabs.
class BrowserDesk extends StatefulWidget {
  const BrowserDesk({super.key, required this.controller, this.visible = true});

  final BrowserController controller;
  final bool visible;

  @override
  State<BrowserDesk> createState() => _BrowserDeskState();
}

class _BrowserDeskState extends State<BrowserDesk> {
  final _address = TextEditingController();
  final _focus = FocusNode();
  BrowserState? _draftPage;
  int? _view;
  bool _hasFocus = false;

  BrowserController get controller => widget.controller;

  @override
  void dispose() {
    _focus.dispose();
    _address.dispose();
    super.dispose();
  }

  void _notice(String message) {
    if (!mounted) return;
    ScaffoldMessenger.maybeOf(context)
      ?..hideCurrentSnackBar()
      ..showSnackBar(SnackBar(content: Text(message)));
  }

  Future<void> _run(Future<String?> action) async {
    final message = await action;
    if (message != null && mounted) _notice(message);
  }

  Future<void> _submit(BrowserState page) async {
    final address = _address.text.trim();
    if (address.isEmpty) {
      _focus.requestFocus();
      return;
    }
    final bound = _draftPage ?? page;
    if (bound.active != page.active || bound.view != page.view) {
      _draftPage = page;
      _notice('标签已切换，请确认地址后再打开');
      return;
    }
    final result = await controller.open(page, address);
    if (!mounted) return;
    if (result != null) {
      _notice(result);
    } else if (_address.text.trim() == address) {
      _address.clear();
      _draftPage = null;
      _focus.unfocus();
    }
  }

  Future<void> _confirmClose(BrowserState page) async {
    final label = page.selected?.label ?? '当前页面';
    final confirmed = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: const Text('关闭当前标签？'),
        content: Text(
          '$label\n未提交的内容可能会丢失。',
          maxLines: 4,
          overflow: TextOverflow.ellipsis,
        ),
        scrollable: true,
        actions: [
          TextButton(
            onPressed: () => Navigator.pop(context, false),
            child: const Text('取消'),
          ),
          FilledButton(
            onPressed: () => Navigator.pop(context, true),
            child: const Text('关闭标签'),
          ),
        ],
      ),
    );
    if (confirmed == true && mounted) await _run(controller.closeTab(page));
  }

  @override
  Widget build(BuildContext context) {
    if (!widget.visible || !TickerMode.valuesOf(context).enabled)
      return const SizedBox.shrink();
    if (kIsWeb || defaultTargetPlatform != TargetPlatform.android) {
      return _placeholder('请在天玄 Android 应用内打开浏览器');
    }
    return ListenableBuilder(
      listenable: controller,
      builder: (context, _) {
        if (controller.offline) {
          return _placeholder('本机浏览器未连接', '重新连接', controller.retry);
        }
        final latest = controller.page;
        final page = latest?.view == _view ? latest : null;
        final intercept =
            _hasFocus && !_focus.hasFocus && page?.canBack == true;
        return FocusScope(
          onFocusChange: (value) {
            if (mounted) setState(() => _hasFocus = value);
          },
          child: PopScope(
            canPop: !intercept,
            onPopInvokedWithResult: (didPop, _) {
              if (!didPop && intercept && page != null)
                _run(controller.back(page));
            },
            child: LayoutBuilder(
              builder: (context, constraints) {
                final short = constraints.maxHeight < 208;
                final wide = constraints.maxWidth >= 540;
                final height = (MediaQuery.textScalerOf(context).scale(15) + 32)
                    .clamp(52.0, 100.0)
                    .toDouble();
                return Column(
                  children: [
                    if (!short) _tabs(page),
                    Expanded(child: _viewport(page)),
                    if (constraints.maxHeight >= height)
                      _controls(page, height, wide, short),
                  ],
                );
              },
            ),
          ),
        );
      },
    );
  }

  Widget _viewport(BrowserState? page) {
    final loading = page == null || page.status == 'detached';
    final progress = page?.progress;
    return Stack(
      fit: StackFit.expand,
      children: [
        AndroidView(
          viewType: browserViewType,
          creationParams: const {'v': 1},
          creationParamsCodec: const StandardMessageCodec(),
          gestureRecognizers: {
            Factory<EagerGestureRecognizer>(EagerGestureRecognizer.new),
          },
          onPlatformViewCreated: (id) {
            if (mounted) setState(() => _view = id);
          },
        ),
        if (loading)
          _placeholder('正在连接本机浏览器')
        else if (page.status == 'empty')
          _placeholder(
            '还没有打开的标签页',
            '打开天玄起始页',
            controller.pending ? null : () => _run(controller.newTab(page)),
          )
        else if (page.status == 'busy')
          _placeholder('此页面正在另一个窗格中显示')
        else if (!page.ready)
          _placeholder('本机浏览器尚未就绪')
        else if (progress != null && progress < 100)
          Align(
            alignment: Alignment.topCenter,
            child: LinearProgressIndicator(
              value: progress > 0 ? progress / 100 : null,
              minHeight: 2,
              semanticsLabel: '页面加载',
            ),
          ),
      ],
    );
  }

  Widget _placeholder(String text, [String? label, VoidCallback? onTap]) {
    final theme = Theme.of(context);
    return ColoredBox(
      color: theme.colorScheme.surface,
      child: Center(
        child: SingleChildScrollView(
          padding: const EdgeInsets.all(16),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              Icon(
                Icons.explore_outlined,
                size: 36,
                color: theme.colorScheme.primary,
              ),
              const SizedBox(height: 12),
              Text(
                text,
                textAlign: TextAlign.center,
                style: theme.textTheme.bodyMedium,
              ),
              if (label != null) ...[
                const SizedBox(height: 16),
                FilledButton.tonal(onPressed: onTap, child: Text(label)),
              ],
            ],
          ),
        ),
      ),
    );
  }

  Widget _tabs(BrowserState? page) {
    final theme = Theme.of(context);
    final colors = theme.colorScheme;
    final tabs = page?.tabs ?? const <BrowserTab>[];
    final enabled = page != null && page.canNavigate && !controller.pending;
    return SizedBox(
      height: (MediaQuery.textScalerOf(context).scale(13) + 32)
          .clamp(48.0, 88.0)
          .toDouble(),
      child: Row(
        children: [
          Expanded(
            child: ListView.separated(
              scrollDirection: Axis.horizontal,
              padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 4),
              itemCount: tabs.length,
              separatorBuilder: (_, _) => const SizedBox(width: 6),
              itemBuilder: (context, index) {
                final tab = tabs[index];
                final active = page?.active == tab.key;
                return Semantics(
                  selected: active,
                  button: true,
                  child: Material(
                    color: active
                        ? colors.secondaryContainer
                        : colors.surfaceContainerLow,
                    borderRadius: BorderRadius.circular(14),
                    clipBehavior: Clip.antiAlias,
                    child: InkWell(
                      onTap: !enabled || active
                          ? null
                          : () => _run(controller.selectTab(page, tab.key)),
                      child: Container(
                        alignment: Alignment.center,
                        padding: const EdgeInsets.symmetric(horizontal: 14),
                        constraints: const BoxConstraints(maxWidth: 172),
                        child: Text(
                          tab.label,
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: theme.textTheme.labelMedium?.copyWith(
                            color: active
                                ? colors.onSecondaryContainer
                                : colors.onSurfaceVariant,
                          ),
                        ),
                      ),
                    ),
                  ),
                );
              },
            ),
          ),
          IconButton(
            tooltip: tabs.length >= 8 ? '已达 8 个标签上限' : '新标签页',
            onPressed: !enabled || tabs.length >= 8
                ? null
                : () => _run(controller.newTab(page)),
            icon: const Icon(Icons.add_rounded),
          ),
        ],
      ),
    );
  }

  Widget _controls(BrowserState? page, double height, bool wide, bool short) {
    final enabled = page != null && page.canNavigate && !controller.pending;
    final ready = enabled && page.ready;
    final selected = page?.selected;
    final hint = selected?.origin == 'https://newtab.tianxuan.app'
        ? '输入网址'
        : selected?.origin ?? '输入网址';
    return SizedBox(
      height: height,
      child: Row(
        children: [
          IconButton(
            tooltip: '后退',
            onPressed: ready && page.canBack
                ? () => _run(controller.back(page))
                : null,
            icon: const Icon(Icons.arrow_back_rounded),
          ),
          if (wide) ...[
            IconButton(
              tooltip: '前进',
              onPressed: ready && page.canForward
                  ? () => _run(controller.forward(page))
                  : null,
              icon: const Icon(Icons.arrow_forward_rounded),
            ),
            IconButton(
              tooltip: '刷新',
              onPressed: ready ? () => _run(controller.refresh(page)) : null,
              icon: const Icon(Icons.refresh_rounded),
            ),
          ],
          Expanded(
            child: TextField(
              controller: _address,
              focusNode: _focus,
              enabled: enabled,
              autocorrect: false,
              enableSuggestions: false,
              enableIMEPersonalizedLearning: false,
              keyboardType: TextInputType.url,
              textInputAction: TextInputAction.go,
              maxLines: 1,
              style: Theme.of(context).textTheme.bodyMedium,
              decoration: InputDecoration(
                hintText: hint,
                hintMaxLines: 1,
                filled: true,
                border: OutlineInputBorder(
                  borderRadius: BorderRadius.circular(18),
                  borderSide: BorderSide.none,
                ),
                isDense: true,
                contentPadding: const EdgeInsets.symmetric(
                  horizontal: 12,
                  vertical: 10,
                ),
              ),
              onChanged: (value) {
                if (value.isEmpty) {
                  _draftPage = null;
                } else {
                  _draftPage ??= page;
                }
              },
              onSubmitted: (_) {
                if (enabled) unawaited(_submit(page));
              },
            ),
          ),
          IconButton(
            tooltip: '打开网址',
            onPressed: enabled ? () => _submit(page) : null,
            icon: const Icon(Icons.arrow_upward_rounded),
          ),
          PopupMenuButton<VoidCallback>(
            enabled: enabled,
            tooltip: '标签页操作',
            onSelected: (action) => action(),
            itemBuilder: (context) {
              if (page == null) return [];
              PopupMenuItem<VoidCallback> item(
                String label,
                VoidCallback? action,
              ) => PopupMenuItem(
                enabled: action != null,
                value: action,
                child: Text(
                  label,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                ),
              );
              return [
                if (!wide) ...[
                  item(
                    '前进',
                    page.canForward
                        ? () => _run(controller.forward(page))
                        : null,
                  ),
                  item(
                    '刷新',
                    ready ? () => _run(controller.refresh(page)) : null,
                  ),
                ],
                if (short) ...[
                  item(
                    '新标签页',
                    page.tabs.length < 8
                        ? () => _run(controller.newTab(page))
                        : null,
                  ),
                  for (final tab in page.tabs)
                    item(
                      tab.label,
                      () => _run(controller.selectTab(page, tab.key)),
                    ),
                ],
                if (page.canInspectHome)
                  item('查看起始页暂停状态', () => _run(controller.inspectHome(page))),
                item('关闭当前标签', ready ? () => _confirmClose(page) : null),
              ];
            },
          ),
        ],
      ),
    );
  }
}

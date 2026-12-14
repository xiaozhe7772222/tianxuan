import 'dart:io';

import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';
import 'package:tianxuan_flutter_ui/tianxuan_flutter_ui.dart';

import 'fixture_evidence.dart';
import 'fixture_workspace.dart';
import 'session_sample_panel.dart';
import 'task_bridge.dart';
import 'workspace_selftest_button.dart';

Future<void> main() async {
  WidgetsFlutterBinding.ensureInitialized();
  var nativeStatus = '原生策略未验证';
  try {
    final policy = TaskPolicyBridge.open();
    if (policy.allows(0, 1) && !policy.allows(6, 1)) {
      nativeStatus = 'Rust 任务策略已加载';
    } else {
      nativeStatus = 'Rust 任务策略结果不匹配';
    }
  } on Object {
    nativeStatus = 'Rust 原生库未就绪';
  }
  try {
    const host = MethodChannel('top.wkbin.tianxuan.rewrite/workspace');
    final path = await host.invokeMethod<String>('appFilesDirectory');
    if (path == null || path.isEmpty) {
      throw StateError('The application files directory is unavailable.');
    }
    final files = await FixtureWorkspace.openPrivate(Directory(path));
    runApp(TianXuanPreview(files: files, nativeStatus: nativeStatus));
  } on Object {
    runApp(
      MaterialApp(
        title: '天玄 · 重写预览',
        home: Scaffold(
          body: Center(child: Text('无法创建隔离示例工作区。\n$nativeStatus')),
        ),
      ),
    );
  }
}

class TianXuanPreview extends StatelessWidget {
  const TianXuanPreview({
    super.key,
    required this.files,
    required this.nativeStatus,
  });
  final FixtureWorkspace files;
  final String nativeStatus;

  @override
  Widget build(BuildContext context) => _FixtureSession(this);
}

// A new instance, even with the same display name, owns a new editor and totals.
class _FixtureSession extends StatefulWidget {
  _FixtureSession(this.preview) : super(key: ObjectKey(preview.files));
  final TianXuanPreview preview;

  @override
  State<_FixtureSession> createState() => _FixtureSessionState();
}

class _FixtureSessionState extends State<_FixtureSession> {
  final _totals = ValueNotifier((opens: 0, saves: 0));
  late final _files = FixtureEvidenceFiles(widget.preview.files, _observe);
  late final WorkspaceController controller = WorkspaceController(
    project: FixtureWorkspace.project,
    files: _files,
  );

  // Count completed operations, not permissions or the current draft's state.
  // The listener is synchronous: one callback per completion in this binding.
  void _observe(FixtureSignal signal) {
    if (!mounted ||
        !signal.binding.active ||
        !identical(signal.binding, _files.binding)) {
      return;
    }
    final old = _totals.value;
    switch (signal.kind) {
      case FixtureSignalKind.documentOpened:
        _totals.value = (opens: old.opens + 1, saves: old.saves);
      case FixtureSignalKind.changedTextCommitted:
        _totals.value = (opens: old.opens, saves: old.saves + 1);
      default:
        return;
    }
  }

  @override
  void dispose() {
    _files.stopObserving();
    controller.dispose();
    _totals.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => MaterialApp(
    title: '天玄 · 重写预览',
    debugShowCheckedModeBanner: false,
    theme: ThemeData(
      useMaterial3: true,
      brightness: Brightness.light,
      colorSchemeSeed: const Color(0xff374f6b),
    ),
    home: Scaffold(
      body: SafeArea(
        child: IdeShell(
          controller: controller,
          surfaces: IdeSurfaces(
            chat: (_, session) => SessionPreviewPane(visible: session.visible),
          ),
        ),
      ),
      bottomNavigationBar: SafeArea(
        top: false,
        child: Padding(
          padding: const EdgeInsets.symmetric(horizontal: 16),
          child: Row(
            children: [
              Expanded(
                child: SingleChildScrollView(
                  scrollDirection: Axis.horizontal,
                  child: Row(
                    children: [
                      ValueListenableBuilder(
                        valueListenable: _totals,
                        builder: (context, totals, _) => Semantics(
                          liveRegion: true,
                          child: Text(
                            '本次临时示例 · 打开 ${totals.opens} 次 · 保存修改 ${totals.saves} 次',
                            key: const ValueKey('preview.fixtureCounts'),
                            style: const TextStyle(fontWeight: FontWeight.w600),
                          ),
                        ),
                      ),
                      const SizedBox(width: 24),
                      Text('迁移预览 · 仅操作隔离示例 · ${widget.preview.nativeStatus}'),
                    ],
                  ),
                ),
              ),
              const SizedBox(width: 8),
              const WorkspaceSelftestButton(),
            ],
          ),
        ),
      ),
    ),
  );
}

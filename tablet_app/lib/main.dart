import 'package:material_ui/material_ui.dart';
import 'package:tianxuan_flutter_ui/tianxuan_flutter_ui.dart';

import 'fixture_workspace.dart';
import 'task_bridge.dart';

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
    final files = await FixtureWorkspace.create();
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

class TianXuanPreview extends StatefulWidget {
  const TianXuanPreview({
    super.key,
    required this.files,
    required this.nativeStatus,
  });
  final WorkspaceFiles files;
  final String nativeStatus;

  @override
  State<TianXuanPreview> createState() => _TianXuanPreviewState();
}

class _TianXuanPreviewState extends State<TianXuanPreview> {
  late final WorkspaceController controller = WorkspaceController(
    project: FixtureWorkspace.project,
    files: widget.files,
  );

  @override
  void dispose() {
    controller.dispose();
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
      body: SafeArea(child: IdeShell(controller: controller)),
      bottomNavigationBar: SafeArea(
        top: false,
        child: Padding(
          padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 8),
          child: Text('迁移预览 · 仅操作隔离示例 · ${widget.nativeStatus}'),
        ),
      ),
    ),
  );
}

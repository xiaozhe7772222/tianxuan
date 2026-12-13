import 'package:material_ui/material_ui.dart';

import 'workspace_selftest.dart';

/// No lookup, execution, or automatic retry from startup or widget builds.
final class WorkspaceSelftestButton extends StatelessWidget {
  const WorkspaceSelftestButton({super.key}) : _run = WorkspaceSelftest.android;

  @visibleForTesting
  const WorkspaceSelftestButton.withRunner(this._run, {super.key});

  final WorkspaceSelftest Function() _run;
  static const _title = '内置合成自检';

  void _show(BuildContext context) {
    if (!context.mounted || ModalRoute.of(context)?.isCurrent != true) return;
    // Exactly one synchronous run per explicit action. A route rebuild,
    // rotation or text-scale change must not generate a second report.
    final report = _run();
    showDialog<void>(
      context: context,
      builder: (dialog) => Dialog(
        key: const ValueKey('preview.selftest.dialog'),
        insetPadding: const EdgeInsets.symmetric(horizontal: 12, vertical: 8),
        constraints: const BoxConstraints(maxWidth: 480),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            Padding(
              padding: const EdgeInsets.only(left: 20, right: 4),
              child: Row(
                children: [
                  Expanded(
                    child: Text(
                      _title,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: Theme.of(dialog).textTheme.titleMedium,
                    ),
                  ),
                  IconButton(
                    key: const ValueKey('preview.selftest.close'),
                    tooltip: '关闭自检',
                    icon: const Icon(Icons.close_rounded),
                    onPressed: () {
                      if (dialog.mounted &&
                          ModalRoute.of(dialog)?.isCurrent == true) {
                        Navigator.of(dialog).pop();
                      }
                    },
                  ),
                ],
              ),
            ),
            Flexible(
              child: SingleChildScrollView(
                key: const ValueKey('preview.selftest.scroll'),
                padding: const EdgeInsets.fromLTRB(20, 4, 20, 20),
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    Text(
                      report.block?.message ?? '符合预期：${report.passed} / 5',
                      key: const ValueKey('preview.selftest.summary'),
                      style: const TextStyle(fontWeight: FontWeight.bold),
                    ),
                    const SizedBox(height: 8),
                    const Text('仅用固定样例，不读取或修改现有项目。第 3–5 项核对模拟故障，不代表设备权限。'),
                    for (final sample in WorkspaceSample.values) ...[
                      const Divider(height: 24),
                      Wrap(
                        alignment: WrapAlignment.spaceBetween,
                        spacing: 8,
                        runSpacing: 4,
                        children: [
                          Text('${sample.id}. ${sample.label}'),
                          Text(
                            report.outcome(sample).label,
                            key: ValueKey(
                              'preview.selftest.result.${sample.id}',
                            ),
                            style: const TextStyle(fontWeight: FontWeight.w600),
                          ),
                        ],
                      ),
                    ],
                  ],
                ),
              ),
            ),
          ],
        ),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    const key = ValueKey('preview.selftest.run');
    const icon = Icon(Icons.fact_check_outlined);
    if (MediaQuery.sizeOf(context).width < 520 ||
        MediaQuery.textScalerOf(context).scale(14) > 24) {
      return IconButton(
        key: key,
        tooltip: _title,
        onPressed: () => _show(context),
        icon: icon,
      );
    }
    return TextButton.icon(
      key: key,
      onPressed: () => _show(context),
      icon: icon,
      label: const Text(_title),
    );
  }
}

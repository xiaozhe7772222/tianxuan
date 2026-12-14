part of 'workspace_desk.dart';

class _Editor extends StatefulWidget {
  const _Editor({super.key, required this.controller, required this.document});
  final WorkspaceController controller;
  final WorkspacePreview document;

  @override
  State<_Editor> createState() => _EditorState();
}

class _EditorState extends State<_Editor> {
  late final TextEditingController _text = TextEditingController(
    text: widget.controller.draftText ?? widget.document.text,
  );

  @override
  void dispose() {
    _text.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    return ColoredBox(
      color: theme.colorScheme.surfaceContainerLowest,
      child: TextField(
        key: const ValueKey('workspace-editor'),
        controller: _text,
        readOnly: widget.controller.state.busy,
        onChanged: (value) =>
            widget.controller.updateDraft(widget.document.id, value),
        maxLines: null,
        minLines: null,
        expands: true,
        textAlignVertical: TextAlignVertical.top,
        autocorrect: false,
        enableSuggestions: false,
        enableIMEPersonalizedLearning: false,
        smartDashesType: SmartDashesType.disabled,
        smartQuotesType: SmartQuotesType.disabled,
        keyboardType: TextInputType.multiline,
        decoration: const InputDecoration(
          hintText: '空文件',
          border: InputBorder.none,
          contentPadding: EdgeInsets.all(16),
        ),
        style: theme.textTheme.bodyMedium?.copyWith(
          fontFamily: 'monospace',
          height: 1.55,
        ),
      ),
    );
  }
}

class _RecoveredDraft extends StatelessWidget {
  const _RecoveredDraft({required this.controller});
  final WorkspaceController controller;

  @override
  Widget build(BuildContext context) {
    final draft = controller.recoveredText!;
    return SingleChildScrollView(
      primary: false,
      padding: const EdgeInsets.all(16),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Text(
            controller.recoveredName!,
            style: Theme.of(context).textTheme.titleMedium,
          ),
          const SizedBox(height: 8),
          const Text('这份草稿仅保留在内存中。原文件已断开，不能写入其他项目。'),
          const SizedBox(height: 12),
          Wrap(
            spacing: 8,
            children: [
              FilledButton.tonal(
                onPressed: () => _copy(context, draft),
                child: const Text('复制草稿'),
              ),
              TextButton(
                onPressed: () async {
                  if (await _confirmDiscard(context) &&
                      context.mounted &&
                      controller.recoveredText == draft) {
                    controller.discardRecovery();
                  }
                },
                child: const Text('丢弃草稿'),
              ),
            ],
          ),
          const Divider(),
          SelectableText(draft),
        ],
      ),
    );
  }
}

Future<void> _back(BuildContext context, WorkspaceController controller) async {
  final discard = controller.dirty;
  final prior = controller.state.preview?.id;
  if (discard && !await _confirmDiscard(context)) return;
  if (!context.mounted || prior != controller.state.preview?.id) return;
  await controller.back(discardDraft: discard);
}

Future<bool> _confirmDiscard(BuildContext context) async =>
    await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        scrollable: true,
        title: const Text('丢弃未保存的修改？'),
        content: const Text('草稿不会写入原文件。'),
        actions: [
          TextButton(
            onPressed: () => Navigator.pop(context, false),
            child: const Text('保留'),
          ),
          TextButton(
            onPressed: () => Navigator.pop(context, true),
            child: const Text('丢弃'),
          ),
        ],
      ),
    ) ??
    false;

Future<void> _save(
  BuildContext context,
  WorkspaceController controller,
  String id,
) async {
  final text = controller.draftText;
  if (text == null) return;
  final saved = await controller.save(id, text);
  if (saved && context.mounted) _notice(context, '已保存到原文件');
}

Future<void> _copy(BuildContext context, String draft) async {
  try {
    await Clipboard.setData(ClipboardData(text: draft));
    if (context.mounted) _notice(context, '已复制草稿');
  } on PlatformException {
    if (context.mounted) _notice(context, '复制失败，请手动选取文本');
  }
}

void _notice(BuildContext context, String message) {
  ScaffoldMessenger.of(context)
    ..hideCurrentSnackBar()
    ..showSnackBar(SnackBar(content: Text(message)));
}

void _showIssue(BuildContext context, String message) {
  showDialog<void>(
    context: context,
    builder: (context) => AlertDialog(
      scrollable: true,
      content: Text(message),
      actions: [
        TextButton(
          onPressed: () => Navigator.pop(context),
          child: const Text('关闭'),
        ),
      ],
    ),
  );
}

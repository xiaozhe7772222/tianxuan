part of 'ide_shell.dart';

/// The title, full path and every decision share a single scrollable area.
/// AlertDialog.scrollable would still reserve a fixed-height action bar,
/// which can exceed the whole available window once the IME is visible.
class _SavePrompt extends StatefulWidget {
  const _SavePrompt({required this.path});
  final String path;

  @override
  State<_SavePrompt> createState() => _SavePromptState();
}

class _SavePromptState extends State<_SavePrompt> {
  // Never open the next file's prompt at the previous file's discard action.
  final _scroll = ScrollController(keepScrollOffset: false);

  @override
  void dispose() {
    _scroll.dispose();
    super.dispose();
  }

  void _finish([_Decision? decision]) {
    if (ModalRoute.of(context)?.isCurrent == true) {
      Navigator.of(context).pop(decision);
    }
  }

  @override
  Widget build(BuildContext context) {
    return Dialog(
      semanticsRole: SemanticsRole.alertDialog,
      insetPadding: const EdgeInsets.symmetric(horizontal: 12, vertical: 4),
      constraints: const BoxConstraints(maxWidth: 460),
      shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(16)),
      clipBehavior: Clip.antiAlias,
      backgroundColor: Colors.white,
      child: Semantics(
        scopesRoute: true,
        explicitChildNodes: true,
        child: Scrollbar(
          controller: _scroll,
          thumbVisibility: true,
          child: SingleChildScrollView(
            key: const ValueKey('ide.unsaved.scroll'),
            controller: _scroll,
            padding: const EdgeInsets.fromLTRB(16, 8, 12, 8),
            child: Column(
              mainAxisSize: MainAxisSize.min,
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                Row(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Expanded(
                      flex: 6,
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
                          Semantics(
                            header: true,
                            namesRoute: true,
                            child: const Text(
                              '保存修改？',
                              style: TextStyle(
                                fontSize: 17,
                                fontWeight: FontWeight.w600,
                                color: _ink,
                              ),
                            ),
                          ),
                          const SizedBox(height: 3),
                          Text(
                            widget.path,
                            style: const TextStyle(fontSize: 13, color: _muted),
                          ),
                        ],
                      ),
                    ),
                    Flexible(
                      flex: 5,
                      child: Align(
                        alignment: Alignment.topRight,
                        child: TextButton(
                          onPressed: _finish,
                          child: const Text('继续编辑'),
                        ),
                      ),
                    ),
                  ],
                ),
                const SizedBox(height: 8),
                Wrap(
                  alignment: WrapAlignment.end,
                  spacing: 8,
                  runSpacing: 4,
                  children: [
                    TextButton(
                      style: TextButton.styleFrom(
                        foregroundColor: const Color(0xffac2828),
                      ),
                      onPressed: () => _finish(_Decision.discard),
                      child: const Text('放弃修改'),
                    ),
                    FilledButton(
                      onPressed: () => _finish(_Decision.save),
                      child: const Text('保存并关闭'),
                    ),
                  ],
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}

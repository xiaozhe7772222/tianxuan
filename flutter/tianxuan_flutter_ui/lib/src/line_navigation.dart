part of 'ide_shell.dart';

/// Only the active, ready editor owns a line map. Selection changes reuse
/// the existing map; a new draft invalidates every old offset.
class _LineGuide extends ChangeNotifier {
  SourceLines index = SourceLines('');
  int? current;
  EditorBuffer? _owner;
  DialogRoute<int>? _route;
  bool get showing => _route != null;

  void follow(EditorBuffer? active) {
    final next = active?.ready == true ? active : null;
    if (identical(next, _owner)) return;
    _detach();
    _owner = next;
    next?.text.addListener(_changed);
    _changed(force: true);
  }

  void _changed({bool force = false}) {
    final value = _owner?.text.value;
    final source = value?.text ?? '';
    final changed = source != index.source;
    if (changed) index = SourceLines(source);
    final offset = value?.selection.extentOffset ?? -1;
    final line = offset >= 0 && offset <= source.length
        ? index.lineAt(offset)
        : null;
    if (!force && !changed && line == current) return;
    current = line;
    notifyListeners();
  }

  void _detach() {
    _owner?.text.removeListener(_changed);
    _owner = null;
    final route = _route;
    _route = null;
    if (route == null) return;
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (route.isActive) route.navigator?.removeRoute(route);
    });
    WidgetsBinding.instance.ensureVisualUpdate();
  }

  @override
  void dispose() {
    _detach();
    super.dispose();
  }

  Future<void> jump(
    BuildContext context,
    FocusNode editor, {
    required bool keyboard,
    required VoidCallback revealEditor,
  }) async {
    final buffer = _owner;
    if (buffer == null || showing) return;
    final nav = Navigator.of(context, rootNavigator: true);
    final route = DialogRoute<int>(
      context: context,
      themes: InheritedTheme.capture(from: context, to: nav.context),
      builder: (_) => identical(_owner, buffer)
          ? _JumpPrompt(guide: this)
          : const SizedBox.shrink(),
    );
    _route = route;
    final line = await nav.push(route);
    if (!identical(_route, route)) {
      // A tab change retired this prompt. Navigator can still restore the
      // shared editor node, which now belongs to a different activation.
      if (context.mounted && _route == null) editor.unfocus();
      return;
    }
    _route = null;
    if (line == null ||
        line < 1 ||
        line > index.count ||
        !identical(_owner, buffer))
      return;
    final composition = buffer.text.value.composing;
    if (composition.isValid && !composition.isCollapsed) return;
    // A fold can hide the editor behind a previously adjacent tool. Bring
    // the target into view without unmounting the host session.
    if (!editor.canRequestFocus) revealEditor();
    final position = index.start(line);
    final snapshot = index;
    buffer.text.selection = TextSelection.collapsed(offset: position);
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!identical(_owner, buffer) ||
          !identical(snapshot, index) ||
          buffer.text.selection.extentOffset != position)
        return;
      if (keyboard && editor.canRequestFocus) editor.requestFocus();
      final field = editor.context
          ?.findAncestorStateOfType<EditableTextState>();
      if (field != null && identical(field.widget.controller, buffer.text)) {
        field.bringIntoView(TextPosition(offset: position));
      }
    });
    WidgetsBinding.instance.ensureVisualUpdate();
  }
}

class _JumpPrompt extends StatefulWidget {
  const _JumpPrompt({required this.guide});
  final _LineGuide guide;

  @override
  State<_JumpPrompt> createState() => _JumpPromptState();
}

class _JumpPromptState extends State<_JumpPrompt> {
  final _input = TextEditingController();
  static final _digits = RegExp(r'^[0-9]+$');
  bool get _composing =>
      _input.value.composing.isValid && !_input.value.composing.isCollapsed;
  int? get _target {
    final text = _input.text;
    if (_composing || !_digits.hasMatch(text)) return null;
    final number = int.tryParse(text);
    if (number == null || number < 1 || number > widget.guide.index.count)
      return null;
    return number;
  }

  @override
  void dispose() {
    _input.dispose();
    super.dispose();
  }

  void _accept() {
    final line = _target;
    if (line != null && ModalRoute.of(context)?.isCurrent == true) {
      Navigator.of(context).pop(line);
    }
  }

  void _cancel() {
    if (ModalRoute.of(context)?.isCurrent == true) Navigator.of(context).pop();
  }

  KeyEventResult _key(FocusNode node, KeyEvent event) {
    if (event is KeyUpEvent) return KeyEventResult.ignored;
    if (_composing) return KeyEventResult.skipRemainingHandlers;
    final key = event.logicalKey;
    if (key != LogicalKeyboardKey.enter &&
        key != LogicalKeyboardKey.numpadEnter &&
        key != LogicalKeyboardKey.escape)
      return KeyEventResult.ignored;
    if (event is KeyDownEvent) {
      if (key == LogicalKeyboardKey.escape) {
        _cancel();
      } else {
        _accept();
      }
    }
    return KeyEventResult.handled;
  }

  @override
  Widget build(BuildContext context) {
    return Dialog(
      insetPadding: const EdgeInsets.symmetric(horizontal: 12, vertical: 4),
      constraints: const BoxConstraints(maxWidth: 420),
      clipBehavior: Clip.antiAlias,
      backgroundColor: Colors.white,
      shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(16)),
      child: ListenableBuilder(
        listenable: Listenable.merge([widget.guide, _input]),
        builder: (context, _) {
          final lines = widget.guide.index;
          return SingleChildScrollView(
            padding: const EdgeInsets.fromLTRB(14, 6, 4, 4),
            child: Column(
              mainAxisSize: MainAxisSize.min,
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Row(
                  children: [
                    const Text(
                      '跳转到行',
                      style: TextStyle(
                        fontSize: 14,
                        fontWeight: FontWeight.w600,
                        color: _ink,
                      ),
                    ),
                    const SizedBox(width: 12),
                    Expanded(
                      child: Text(
                        lines.stats,
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: const TextStyle(fontSize: 12, color: _muted),
                      ),
                    ),
                  ],
                ),
                Row(
                  children: [
                    Expanded(
                      child: Focus(
                        canRequestFocus: false,
                        onKeyEvent: _key,
                        child: TextField(
                          key: const ValueKey('ide.line.input'),
                          controller: _input,
                          autofocus: true,
                          keyboardType: TextInputType.number,
                          textInputAction: TextInputAction.go,
                          autocorrect: false,
                          enableSuggestions: false,
                          onEditingComplete: () {},
                          onSubmitted: (_) => _accept(),
                          decoration: InputDecoration(
                            isCollapsed: true,
                            border: InputBorder.none,
                            hintText: '1–' + lines.count.toString(),
                          ),
                          style: const TextStyle(fontSize: 15, color: _ink),
                        ),
                      ),
                    ),
                    IconButton(
                      key: const ValueKey('ide.line.go'),
                      tooltip: '前往该行',
                      onPressed: _target == null ? null : _accept,
                      icon: const Icon(Icons.arrow_forward_rounded),
                    ),
                    IconButton(
                      key: const ValueKey('ide.line.close'),
                      tooltip: '取消跳转',
                      onPressed: _cancel,
                      icon: const Icon(Icons.close_rounded),
                    ),
                  ],
                ),
                if (_input.text.isNotEmpty && !_composing && _target == null)
                  Semantics(
                    liveRegion: true,
                    child: Text(
                      '请输入 1 到 ' + lines.count.toString() + ' 的整数',
                      style: const TextStyle(
                        color: Color(0xffac2828),
                        fontSize: 13,
                      ),
                    ),
                  ),
              ],
            ),
          );
        },
      ),
    );
  }
}

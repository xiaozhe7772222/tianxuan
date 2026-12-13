import 'dart:async';
import 'dart:isolate';

import 'package:flutter/foundation.dart' show ValueListenable;
import 'package:flutter/widgets.dart';

import 'syntax_lexer.dart';

enum SyntaxStatus {
  plain('纯文本：无着色区间'),
  waiting('语法着色：处理中'),
  colored('语法着色：明亮'),
  composing('纯文本：正在组合输入'),
  long('纯文本：超过着色长度'),
  dense('纯文本：着色区间过多'),
  unavailable('纯文本：着色暂不可用');

  const SyntaxStatus(this.label);
  final String label;
}

bool _composing(TextEditingValue value) =>
    value.composing.isValid && !value.composing.isCollapsed;

/// Only the currently selected editor has a rendered projection. Style
/// completion must NOT mutate TextEditingValue, call its listeners, change
/// undo history, or reconnect the text input client.
final class SyntaxEditingController extends TextEditingController {
  SyntaxEditingController(String path) : extension = _suffix(path);

  static final baseColor = Color(SyntaxColor.base.light);

  static String _suffix(String path) {
    final dot = path.lastIndexOf('.');
    return dot > path.lastIndexOf('/') ? path.substring(dot + 1) : '';
  }

  final String extension;
  final _status = ValueNotifier(SyntaxStatus.plain);
  ValueListenable<SyntaxStatus> get status => _status;
  SyntaxSession? _owner;
  bool _disposed = false;
  String? _source;
  List<TextSpan>? _children;

  static final _styles = {
    for (final style in SyntaxStyle.values)
      style: TextStyle(
        color: Color(style.color.light),
        fontStyle: style.italic == true ? FontStyle.italic : null,
        fontWeight: switch (style.weight) {
          500 => FontWeight.w500,
          700 => FontWeight.w700,
          _ => null,
        },
      ),
  };

  void _reset(SyntaxStatus status) {
    if (_disposed) return;
    _source = null;
    _children = null;
    _status.value = status;
  }

  void _show(SyntaxHighlight? result) {
    if (result == null || result.spanCount - 1 > SyntaxSession.maxOverlays) {
      _reset(SyntaxStatus.dense);
      return;
    }
    if (result.isDark || result.text != text) {
      _reset(SyntaxStatus.unavailable);
      return;
    }
    if (result.spanCount <= 1) {
      _reset(SyntaxStatus.plain);
      return;
    }
    final children = <TextSpan>[];
    var at = 0;
    // The first span is the whole-document base, inherited from the root.
    for (final span in result.spans.skip(1)) {
      if (span.start > at) {
        children.add(TextSpan(text: text.substring(at, span.start)));
      }
      children.add(
        TextSpan(
          style: _styles[span.style],
          text: text.substring(span.start, span.end),
        ),
      );
      at = span.end;
    }
    if (at < text.length) children.add(TextSpan(text: text.substring(at)));
    _source = text;
    _children = List.unmodifiable(children);
    _status.value = SyntaxStatus.colored;
  }

  @override
  TextSpan buildTextSpan({
    required BuildContext context,
    TextStyle? style,
    required bool withComposing,
  }) {
    final children = _children;
    if (children == null || _source != text || _composing(value)) {
      // Preserve Flutter's own IME decoration, including in plain fallback.
      return super.buildTextSpan(
        context: context,
        style: style,
        withComposing: withComposing,
      );
    }
    return TextSpan(
      style: (style ?? const TextStyle()).copyWith(color: baseColor),
      children: children,
    );
  }

  @override
  void dispose() {
    _disposed = true;
    _owner?._detach(clear: false);
    _source = null;
    _children = null;
    _status.dispose();
    super.dispose();
  }
}

typedef SyntaxWorker = Future<SyntaxHighlight?> Function(
  String text,
  String extension,
);

Future<SyntaxHighlight?> _background(String text, String extension) {
  // Capture only the immutable text and extension, never a controller, path,
  // workspace, message port owned by the host, or Flutter rendering object.
  return Isolate.run(() {
    final result = SyntaxHighlight(text, extension, isDark: false);
    return result.spanCount - 1 > SyntaxSession.maxOverlays ? null : result;
  });
}

typedef _Request = ({int ticket, SyntaxEditingController editor, String text});

/// One active workbench, at most one running worker and one replaceable
/// pending snapshot. Revoking a ticket rejects a stale A -> B -> A result.
final class SyntaxSession {
  SyntaxSession({SyntaxWorker worker = _background}) : _worker = worker;
  final SyntaxWorker _worker;
  static const debounce = Duration(milliseconds: 500);
  static const maxOverlays = 1024;

  SyntaxEditingController? _editor;
  String? _seen;
  bool _inComposition = false;
  bool _first = true;
  int _ticket = 0;
  bool _running = false;
  _Request? _pending;
  Timer? _timer;

  void follow(TextEditingController? controller) {
    final next = controller is SyntaxEditingController && !controller._disposed
        ? controller
        : null;
    if (identical(_editor, next)) return;
    _detach(clear: true);
    if (next == null) return;
    // A replacement workbench may mount before the previous one is disposed.
    // Retire the previous observer without clearing the shared projection.
    next._owner?._detach(clear: false);
    _editor = next;
    next._owner = this;
    _first = true;
    _inComposition = false;
    next.addListener(_changed);
    _changed();
  }

  void _detach({required bool clear}) {
    _revoke();
    final previous = _editor;
    _editor = null;
    _seen = null;
    if (previous == null) return;
    previous.removeListener(_changed);
    previous._owner = null;
    if (clear) previous._reset(SyntaxStatus.plain);
  }

  void _revoke() {
    _ticket++;
    _timer?.cancel();
    _timer = null;
    _pending = null;
  }

  void _changed() {
    final editor = _editor!;
    final value = editor.value;
    final composing = _composing(value);
    if (_seen == value.text && _inComposition == composing) return;
    _seen = value.text;
    _inComposition = composing;
    _revoke();
    final immediate = _first;
    if (value.text.isNotEmpty) _first = false;
    if (composing) {
      editor._reset(SyntaxStatus.composing);
    } else if (value.text.isEmpty) {
      editor._reset(SyntaxStatus.plain);
    } else if (value.text.length > SyntaxHighlight.maxLength) {
      editor._reset(SyntaxStatus.long);
    } else {
      final request = (ticket: _ticket, editor: editor, text: value.text);
      editor._reset(SyntaxStatus.waiting);
      if (immediate) {
        _enqueue(request);
      } else {
        _timer = Timer(debounce, () {
          _timer = null;
          _enqueue(request);
        });
      }
    }
  }

  bool _live(_Request request) =>
      request.ticket == _ticket &&
      identical(request.editor, _editor) &&
      identical(request.editor._owner, this) &&
      !request.editor._disposed &&
      !_composing(request.editor.value) &&
      request.editor.text == request.text;

  void _enqueue(_Request request) {
    if (!_live(request)) return;
    if (_running) {
      _pending = request;
    } else {
      unawaited(_run(request));
    }
  }

  Future<void> _run(_Request request) async {
    _running = true;
    try {
      final result = await _worker(request.text, request.editor.extension);
      if (_live(request)) request.editor._show(result);
    } catch (_) {
      if (_live(request)) request.editor._reset(SyntaxStatus.unavailable);
    } finally {
      _running = false;
      final next = _pending;
      _pending = null;
      if (next != null) _enqueue(next);
    }
  }

  void dispose() => follow(null);
}

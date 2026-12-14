/// Opt-in read-only text preview. No registration or startup side effects.
library;

import 'dart:async';
import 'dart:convert';
import 'dart:typed_data' show Endian;

import 'package:flutter/foundation.dart' show ValueListenable;
import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';
import 'package:tianxuan_flutter_ui/tianxuan_flutter_ui.dart'
    show WorkspaceController;

part 'src/selected_text_gate.dart';
part 'src/selected_text_channel.dart';
part 'src/selected_text_view.dart';

/// Mount only for an explicitly trusted host, below a Navigator and Scaffold.
/// Set [owner] to null before retiring its controller. Use object identities,
/// never the project name. No messenger is inferred or probed on mount.
/// Omitting [gate] always leaves the action disabled.
final class PreviewTextAction extends StatefulWidget {
  const PreviewTextAction({
    super.key,
    required this.owner,
    required this.port,
    this.gate,
  });
  final ValueListenable<WorkspaceController?> owner;
  final BinaryMessenger port;
  final PreviewTextGate? gate;

  @override
  State<PreviewTextAction> createState() => _PreviewTextActionState();
}

final class _Visit {
  Completer<bool>? resume;
  bool checking = false;
}

final class _PreviewTextActionState extends State<PreviewTextAction>
    with WidgetsBindingObserver {
  AppLifecycleState? _life;
  WorkspaceController? _owner;
  PreviewTextCheck? _proof;
  final _retired = Expando<bool>();
  _TextChannel? _channel;
  _Visit? _visit;
  MaterialPageRoute<void>? _viewer;
  TextEditingController? _editor;
  String? _draft;
  Object _lease = Object();

  bool get _foreground => _life == AppLifecycleState.resumed;
  PreviewTextAvailability get _availability {
    final gate = widget.gate;
    if (gate == null) return PreviewTextAvailability.disabled;
    final status = gate._for(widget);
    if (status == PreviewTextAvailability.ready &&
        _retired[gate._round!] == true) {
      return PreviewTextAvailability.changing;
    }
    return status;
  }

  bool get _bound =>
      _owner != null &&
      _proof != null &&
      identical(widget.gate?._round, _proof) &&
      _availability == PreviewTextAvailability.ready &&
      identical(_owner, widget.owner.value);

  bool get _currentRoute =>
      mounted && _bound && ModalRoute.of(context)?.isCurrent == true;

  @override
  void initState() {
    super.initState();
    _life = WidgetsBinding.instance.lifecycleState;
    WidgetsBinding.instance.addObserver(this);
    _listen();
  }

  void _listen() {
    final gate = widget.gate;
    if (gate == null || gate._disposed) return;
    gate.addListener(_replace);
    _bind();
  }

  void _bind() {
    if (_availability != PreviewTextAvailability.ready) return;
    _proof = widget.gate!._round;
    _owner = widget.owner.value;
    _owner?.addListener(_changed);
    _follow();
  }

  void _replace() {
    if (!mounted) return;
    setState(() {
      _release();
      _bind();
    });
  }

  void _follow() {
    final next = _owner?.current?.text;
    if (identical(next, _editor)) return;
    _editor?.removeListener(_edit);
    _editor = next;
    _draft = next?.text;
    next?.addListener(_edit);
  }

  void _edit() {
    if (_editor?.text == _draft) return;
    _draft = _editor?.text;
    _changed();
  }

  void _changed() {
    if (!mounted) return;
    _follow();
    setState(_retire);
  }

  void _retire() {
    _lease = Object();
    final visit = _visit;
    _visit = null;
    if (visit == null) return;
    _channel?.cancel();
    final waiter = visit.resume;
    if (waiter != null && !waiter.isCompleted) waiter.complete(false);
  }

  void _detach() {
    _retire();
    _channel?.dispose();
    _channel = null;
    final route = _viewer;
    _viewer = null;
    if (route != null) {
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (route.isActive) route.navigator?.removeRoute(route);
      });
      WidgetsBinding.instance.ensureVisualUpdate();
    }
  }

  void _release() {
    final proof = _proof;
    if (proof != null) _retired[proof] = true;
    _proof = null;
    _owner?.removeListener(_changed);
    _owner = null;
    _editor?.removeListener(_edit);
    _editor = null;
    _draft = null;
    _detach();
  }

  @override
  void didUpdateWidget(PreviewTextAction oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (!identical(oldWidget.owner, widget.owner) ||
        !identical(oldWidget.port, widget.port) ||
        !identical(oldWidget.gate, widget.gate)) {
      oldWidget.gate?.removeListener(_replace);
      _release();
      _listen();
    }
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    if (!_currentRoute) _retire();
  }

  @override
  void dispose() {
    WidgetsBinding.instance.removeObserver(this);
    widget.gate?.removeListener(_replace);
    _release();
    super.dispose();
  }

  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    if (!mounted || _life == state) return;
    if (state == AppLifecycleState.detached) {
      widget.gate?._detachFor(widget);
    }
    setState(() {
      _life = state;
      _lease = Object();
      final visit = _visit;
      if (state == AppLifecycleState.detached) {
        _detach();
      } else if (visit != null) {
        final waiter = visit.resume;
        if (_foreground) {
          if (waiter != null && !waiter.isCompleted) waiter.complete(true);
        } else if (visit.checking ||
            (waiter == null && _channel?.awaitingRead != true)) {
          // The picker itself may temporarily cover our window after read.
          // Never initiate a new read after losing the foreground.
          _retire();
        }
      }
    });
  }

  Future<void> _choose() async {
    if (!_foreground || !_currentRoute || _viewer != null || _visit != null) {
      return;
    }
    final owner = _owner!;
    final editor = owner.current;
    final visit = _Visit();
    setState(() {
      _lease = Object();
      _visit = visit;
    });
    bool current() =>
        identical(_visit, visit) &&
        _currentRoute &&
        _life != AppLifecycleState.detached &&
        identical(_owner, owner) &&
        identical(owner.current, editor);
    final String body;
    try {
      final channel = _channel ??= _TextChannel(
        widget.port,
        widget.gate!._epoch,
      );
      final snapshot = await channel.read(current);
      if (snapshot == null || !current()) return;
      if (!_foreground) {
        // The body may arrive before resume. Wait briefly, retaining no URI.
        final waiter = visit.resume = Completer<bool>();
        final timer = Timer(const Duration(seconds: 5), () {
          if (!waiter.isCompleted) waiter.complete(false);
        });
        try {
          if (!await waiter.future || !current() || !_foreground) return;
        } finally {
          timer.cancel();
          visit.resume = null;
        }
      }
      visit.checking = true;
      final same = await channel.sameBinding(snapshot.id, current);
      if (!current() || !_foreground) return;
      if (!same) throw _Fault.bindingChanged;
      body = snapshot.text;
    } catch (error) {
      if (mounted && current()) {
        final reason = error is _Fault ? error : _Fault.failed;
        final block = reason.block;
        if (block != null) {
          widget.gate!._retire(block);
          return;
        }
        if (!_foreground) return;
        ScaffoldMessenger.of(context)
            .showSnackBar(SnackBar(content: Text(reason.label)));
      }
      return;
    } finally {
      if (mounted && identical(_visit, visit)) setState(_retire);
    }
    if (!mounted || !_foreground || !_currentRoute) return;
    final route = MaterialPageRoute<void>(
      builder: (_) => _SelectedTextView(body),
    );
    _viewer = route;
    try {
      await Navigator.of(context).push(route);
    } finally {
      if (identical(_viewer, route)) _viewer = null;
    }
  }

  @override
  Widget build(BuildContext context) {
    final lease = _lease;
    final pending = _visit != null;
    void activate() {
      if (!identical(lease, _lease) || !_foreground || !_currentRoute) return;
      if (pending) {
        setState(_retire);
      } else {
        unawaited(_choose());
      }
    }

    final onTap = _foreground && _bound ? activate : null;
    final label = pending ? '取消选择' : _availability.label;
    final compact =
        MediaQuery.sizeOf(context).width < 660 ||
        MediaQuery.textScalerOf(context).scale(14) > 21;
    final icon = Icon(pending ? Icons.close_rounded : Icons.file_open_outlined);
    return KeyedSubtree(
      key: ObjectKey(lease),
      child: compact
          ? IconButton(
              key: const ValueKey('preview.pick'),
              tooltip: label,
              icon: icon,
              onPressed: onTap,
            )
          : TextButton.icon(
              key: const ValueKey('preview.pick'),
              onPressed: onTap,
              icon: icon,
              label: Text(label),
            ),
    );
  }
}

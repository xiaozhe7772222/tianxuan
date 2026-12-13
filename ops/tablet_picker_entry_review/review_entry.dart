// Review only. Uses the existing checked channel; no default engine, file or
// permission lookup. A binding query never opens or rereads a document.
part of 'android_picker.dart';

final class PreviewTextAction extends StatefulWidget {
  const PreviewTextAction({super.key, required this.owner, required this.port});
  final WorkspaceController owner;
  final BinaryMessenger port;

  @override
  State<PreviewTextAction> createState() => _PreviewTextActionState();
}

final class _Visit {
  final round = SelectionRound();
  Completer<bool>? resume;
  bool checking = false;
}

final class _PreviewTextActionState extends State<PreviewTextAction>
    with WidgetsBindingObserver {
  AppLifecycleState? _life;
  ChannelPicker? _picker;
  _Visit? _visit;
  MaterialPageRoute<void>? _viewer;
  TextEditingController? _editor;
  String? _draft;
  Object _lease = Object();

  bool get _foreground => _life == AppLifecycleState.resumed;
  bool get _currentRoute =>
      mounted &&
      !widget.owner.disposed &&
      ModalRoute.of(context)?.isCurrent == true;

  @override
  void initState() {
    super.initState();
    _life = WidgetsBinding.instance.lifecycleState;
    WidgetsBinding.instance.addObserver(this);
    _listen();
  }

  void _listen() {
    widget.owner.addListener(_changed);
    _follow();
  }

  void _follow() {
    final next = widget.owner.current?.text;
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
    visit.round.cancel();
    final waiter = visit.resume;
    if (waiter != null && !waiter.isCompleted) waiter.complete(false);
  }

  void _detach() {
    _retire();
    _picker?.dispose();
    _picker = null;
    final route = _viewer;
    _viewer = null;
    if (route != null) {
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (route.isActive) route.navigator?.removeRoute(route);
      });
      WidgetsBinding.instance.ensureVisualUpdate();
    }
  }

  void _unbind(WorkspaceController owner) {
    owner.removeListener(_changed);
    _editor?.removeListener(_edit);
    _editor = null;
    _draft = null;
    _detach();
  }

  @override
  void didUpdateWidget(PreviewTextAction oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (!identical(oldWidget.owner, widget.owner) ||
        !identical(oldWidget.port, widget.port)) {
      _unbind(oldWidget.owner);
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
    _unbind(widget.owner);
    super.dispose();
  }

  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    if (!mounted || _life == state) return;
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
            (waiter == null && _picker?._active?.sent == null)) {
          // Never initiate a read after leaving the foreground. A read already
          // sent may itself be showing a picker outside our Flutter window.
          _retire();
        }
      }
    });
  }

  Future<bool> _sameBinding(ChannelPicker picker) async {
    final ticket = picker._last;
    final lane = picker._lane;
    final original = lane.epoch;
    if (ticket == null || ticket.expired || original == 0 || picker.busy) {
      return false;
    }
    final frame = await picker
        ._send(
          ChannelPicker._codec.encodeMethodCall(
            const MethodCall('selectedText.binding.v1'),
          ),
        )
        .timeout(const Duration(seconds: 3));
    if (!identical(lane.owner, picker) ||
        !identical(ticket, picker._last) ||
        ticket.expired ||
        picker.busy ||
        lane.epoch != original) {
      return false;
    }
    final observed = ChannelPicker._binding(frame);
    // A newer binding seen at publication is authoritative even though this
    // snapshot is rejected. Never issue a read on a subsequent rollback.
    if (observed > original) {
      lane.epoch = observed;
      lane.serial = 0;
    }
    return observed == original;
  }

  Future<void> _choose() async {
    if (!_foreground || !_currentRoute || _viewer != null || _visit != null) {
      return;
    }
    final owner = widget.owner;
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
        identical(widget.owner, owner) &&
        identical(owner.current, editor) &&
        !visit.round.expired;
    final SingleFileSnapshot file;
    try {
      final picker = _picker ??= ChannelPicker(widget.port);
      final snapshot = await visit.round.receive(picker, current: current);
      if (snapshot == null || !current()) return;
      if (!_foreground) {
        // A picker may return before resume. Hold only this checked snapshot,
        // not a URI or grant, and never wait indefinitely for foreground.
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
      final same = await _sameBinding(picker);
      if (!current() || !_foreground) return;
      if (!same) throw SelectionFault.failed;
      file = snapshot;
    } catch (error) {
      if (mounted && current() && _foreground) {
        final reason = error is SelectionFault ? error : SelectionFault.failed;
        ScaffoldMessenger.of(context)
            .showSnackBar(SnackBar(content: Text(reason.label)));
      }
      return;
    } finally {
      if (mounted && identical(_visit, visit)) setState(_retire);
    }
    if (!mounted || !_foreground || !_currentRoute) return;
    final route = MaterialPageRoute<void>(builder: (_) => snapshotViewer(file));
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
    final enabled = _foreground && !widget.owner.disposed;
    void activate() {
      if (!identical(lease, _lease) || !_foreground || !_currentRoute) return;
      if (pending) {
        setState(_retire);
      } else {
        unawaited(_choose());
      }
    }

    final onTap = enabled ? activate : null;
    final icon = Icon(pending ? Icons.close_rounded : Icons.file_open_outlined);
    final label = pending ? '取消选择' : '只读打开单个文本文件';
    final compact = MediaQuery.sizeOf(context).width < 660;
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

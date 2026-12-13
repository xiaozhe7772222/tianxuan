part of '../preview_text_action.dart';

/// Eligibility for a new gesture only. No state here is a file permission.
enum PreviewTextAvailability {
  disabled('只读选择未启用'),
  checking('正在核验只读宿主'),
  unverified('只读宿主未核验'),
  missingPlugin('只读选择插件未注册'),
  inactive('只读宿主未挂接'),
  changing('只读宿主已切换'),
  unavailable('只读通道需重新核验'),
  ready('只读打开单个文本文件');

  const PreviewTextAvailability(this.label);
  final String label;
}

/// Opaque, single-use correlation, never a URI grant or a channel argument.
final class PreviewTextCheck {
  PreviewTextCheck._();
}

/// One trusted host owner. Supply prior in-process observations only; neither
/// beginning nor resolving a check may probe a device or discover a provider.
/// Clear the owner signal before retiring its controller. Call [detach] for
/// native lifecycle changes even if the Flutter tree is not currently mounted.
final class PreviewTextGate extends ChangeNotifier {
  PreviewTextGate(this._scope) {
    _scope.addListener(_ownerChanged);
  }

  final ValueListenable<WorkspaceController?> _scope;
  PreviewTextAvailability _status = PreviewTextAvailability.disabled;
  PreviewTextAvailability get status => _status;
  WorkspaceController? _owner;
  BinaryMessenger? _port;
  PreviewTextCheck? _round;
  // Do not forget which generation a later detach must retire merely
  // because a check is pending or the switch is off. Never own an old engine.
  WeakReference<BinaryMessenger>? _attachmentPort;
  int _epoch = 0;
  bool _disposed = false;

  /// Begin a fresh assessment, retiring even an identical prior binding.
  PreviewTextCheck? begin(BinaryMessenger port) {
    if (_disposed) return null;
    final owner = _scope.value;
    if (owner == null) {
      _retire(PreviewTextAvailability.inactive);
      return null;
    }
    final first = _status == PreviewTextAvailability.disabled;
    final check = PreviewTextCheck._();
    _owner = owner;
    _port = port;
    _round = check;
    _status = first
        ? PreviewTextAvailability.checking
        : PreviewTextAvailability.changing;
    notifyListeners();
    return check;
  }

  /// Return true only for an exact, current, entirely positive assessment.
  /// A negative or unknown answer consumes the ticket too. The epoch must
  /// come from the trusted attachment, not a speculative binding request.
  bool complete(
    PreviewTextCheck check, {
    required bool? applicationVerified,
    required bool? chooserApproved,
    required bool? providerApproved,
    required bool? pluginRegistered,
    required bool? activityAttached,
    required int? attachment,
  }) {
    if (_disposed ||
        !identical(check, _round) ||
        !identical(_owner, _scope.value) ||
        (_status != PreviewTextAvailability.checking &&
            _status != PreviewTextAvailability.changing)) {
      return false;
    }
    if (pluginRegistered == false) {
      _status = PreviewTextAvailability.missingPlugin;
    } else if (applicationVerified != true ||
        chooserApproved != true ||
        providerApproved != true ||
        pluginRegistered != true) {
      _status = PreviewTextAvailability.unverified;
    } else if (activityAttached != true ||
        attachment == null ||
        attachment < 1 ||
        attachment > 0xffffffff) {
      _status = PreviewTextAvailability.inactive;
    } else if (!_TextChannel.acceptAttachment(_port!, attachment)) {
      _retire(PreviewTextAvailability.changing);
      return false;
    } else {
      _attachmentPort = WeakReference(_port!);
      _epoch = attachment;
      _status = PreviewTextAvailability.ready;
    }
    notifyListeners();
    return identical(_round, check) && _status == PreviewTextAvailability.ready;
  }

  void _ownerChanged() {
    if (_owner != null && !identical(_scope.value, _owner)) {
      _retire(PreviewTextAvailability.changing);
    }
  }

  bool _matches(PreviewTextAction action) =>
      identical(_scope, action.owner) &&
      identical(_owner, _scope.value) &&
      identical(_port, action.port);

  PreviewTextAvailability _for(PreviewTextAction action) {
    if (_disposed || _round == null) return _status;
    return _matches(action) ? _status : PreviewTextAvailability.changing;
  }

  void _retire(PreviewTextAvailability reason) {
    _round = null;
    _owner = null;
    _port = null;
    _status = reason;
    notifyListeners();
  }

  void _detachFor(PreviewTextAction action) {
    if (!identical(_scope, action.owner)) return;
    _detachPort(action.port);
  }

  /// A new Activity/engine needs a new check even with the same messenger.
  void detach() => _detachPort(null);

  void _detachPort(BinaryMessenger? only) {
    if (_disposed) return;
    final accepted = _attachmentPort?.target;
    if (accepted != null && (only == null || identical(accepted, only))) {
      _TextChannel.retireAttachment(accepted, _epoch);
      _attachmentPort = null;
      _epoch = 0;
    }
    if (_round != null && (only == null || identical(_port, only))) {
      _retire(PreviewTextAvailability.changing);
    }
  }

  void disable() {
    if (!_disposed && _status != PreviewTextAvailability.disabled) {
      _retire(PreviewTextAvailability.disabled);
    }
  }

  @override
  void dispose() {
    if (_disposed) return;
    _scope.removeListener(_ownerChanged);
    _disposed = true;
    _retire(PreviewTextAvailability.disabled);
    super.dispose();
  }
}

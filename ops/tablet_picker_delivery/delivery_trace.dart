/// Independent, in-memory policy review. No platform calls, messages or documents.
/// One instance per synthetic gesture. All evidence comes from the test driver.
enum Evidence { unknown, contradicted, verified }

/// A returned read flag alone is not evidence of a newly issued grant.
enum Distribution { flagOnly, newTemporaryReadOnly, extraModes }

/// Observations about the recipient, not the identity or powers of the sender.
enum Access { unknown, absent, readUnqualified, readOnly, writable, persistent }

enum AppStage { awaitingResult, reading, holding, presented, stopped }

enum Stop {
  owner,
  senderUnknown,
  senderMismatch,
  provider,
  distribution,
  access,
  unattributedAccess,
  staleObservation,
  cancelled,
  destroyed,
}

/// No URI, request number or payload crosses this boundary.
final class Gesture {
  Gesture._();
}

enum Fixture { marker }

/// Correlates a test report, never a request for an OS probe.
final class Report {
  Report._();
}

final class DeliveryTrace {
  final gesture = Gesture._();

  // Independent OS evidence. Neither cancellation nor destruction edits this
  // history. Tests can report later observations without reviving the app.
  Distribution? _distribution;
  Distribution? get distribution => _distribution;
  Access? _last;
  Access? get last => _last;
  Access? _fresh;
  bool _destroyed = false;
  bool get destroyed => _destroyed;
  Access? get observedAfterDestruction => _destroyed ? _fresh : null;
  Report? _pending;

  AppStage _stage = AppStage.awaitingResult;
  AppStage get stage => _stage;
  Stop? _reason;
  Stop? get reason => _reason;
  Fixture? _held;
  bool get holding => _held != null;

  bool distributed(Gesture key, Distribution fact) {
    if (!identical(key, gesture) || _distribution != null) return false;
    _distribution = fact;
    _barrier();
    return true;
  }

  void _barrier() {
    _pending = null;
    _fresh = null;
  }

  /// Start a synthetic observation window. Reports cannot span a dispatch,
  /// a completed read, destruction, another report window, or another gesture.
  Report? window(Gesture key) {
    if (!identical(key, gesture)) return null;
    _fresh = null;
    return _pending = Report._();
  }

  bool observe(Report report, Access fact) {
    if (!identical(report, _pending)) return false;
    _pending = null;
    _last = _fresh = fact;
    // Later positive observations cannot erase contradictory evidence from
    // this gesture, even if the result callback has not arrived yet.
    if (_distribution == null) {
      if (fact != Access.absent && fact != Access.unknown) {
        _stop(Stop.unattributedAccess);
      }
    } else if (fact != Access.readOnly) {
      _stop(Stop.access);
    }
    return true;
  }

  bool _stop(Stop reason) {
    _reason ??= reason;
    _held = null;
    _stage = AppStage.stopped;
    return false;
  }

  bool _freshReadOnly() {
    if (_fresh == null) return _stop(Stop.staleObservation);
    if (_fresh != Access.readOnly) return _stop(Stop.access);
    return true;
  }

  /// The returned bool authorizes only the fixture's next step, not any I/O.
  bool result(
    Gesture key, {
    required Evidence uniqueOwner,
    required Evidence sender,
    required Evidence provider,
  }) {
    if (!identical(key, gesture) || _stage != AppStage.awaitingResult) {
      return false;
    }
    if (uniqueOwner != Evidence.verified) return _stop(Stop.owner);
    if (sender == Evidence.unknown) return _stop(Stop.senderUnknown);
    if (sender != Evidence.verified) return _stop(Stop.senderMismatch);
    if (provider != Evidence.verified) return _stop(Stop.provider);
    if (_distribution != Distribution.newTemporaryReadOnly) {
      return _stop(Stop.distribution);
    }
    if (!_freshReadOnly()) return false;
    _stage = AppStage.reading;
    return true;
  }

  bool finish(Gesture key, Fixture marker) {
    if (!identical(key, gesture) || _stage != AppStage.reading) return false;
    _barrier();
    _held = marker;
    _stage = AppStage.holding;
    return true;
  }

  /// A fresh independent post-completion sample is required in this model.
  /// Existing Android and Dart candidates do not supply that evidence.
  Fixture? present(Gesture key) {
    if (!identical(key, gesture) || _stage != AppStage.holding) return null;
    if (!_freshReadOnly()) return null;
    final item = _held;
    _held = null;
    _stage = AppStage.presented;
    return item;
  }

  void cancel() => _stop(Stop.cancelled);

  void destroy() {
    if (_destroyed) return;
    _destroyed = true;
    _barrier();
    _stop(Stop.destroyed);
  }
}

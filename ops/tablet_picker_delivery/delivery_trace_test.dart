import 'delivery_trace.dart';

void check(bool value, String message) {
  if (!value) throw StateError(message);
}

const yes = Evidence.verified;
const issued = Distribution.newTemporaryReadOnly;
const marker = Fixture.marker;

void sample(DeliveryTrace t, Access fact) {
  final report = t.window(t.gesture)!;
  check(t.observe(report, fact), 'fresh observation rejected');
  check(!t.observe(report, Access.absent), 'replayed report changed evidence');
  check(t.last == fact, 'last observed access changed');
}

bool receive(DeliveryTrace t, {Evidence sender = yes}) =>
    t.result(t.gesture, uniqueOwner: yes, sender: sender, provider: yes);

DeliveryTrace dispatched() {
  final t = DeliveryTrace();
  check(t.distributed(t.gesture, issued), 'no distribution');
  sample(t, Access.readOnly);
  return t;
}

void noOutput(DeliveryTrace t) {
  check(!receive(t), 'late result reopened gesture');
  check(!t.finish(t.gesture, marker), 'late marker retained');
  check(t.present(t.gesture) == null && !t.holding, 'marker reached UI');
  check(t.stage == AppStage.stopped, 'app use not stopped');
}

void unknownSender() {
  final t = dispatched();
  check(!receive(t, sender: Evidence.unknown), 'unknown sender accepted');
  check(t.reason == Stop.senderUnknown, 'sender not distinguished');
  t.destroy();
  check(t.last == Access.readOnly, 'destroy rewrote last OS observation');
  check(t.observedAfterDestruction == null, 'old access treated as current');
  sample(t, Access.readOnly);
  check(t.observedAfterDestruction == Access.readOnly, 'OS evidence lost');
  noOutput(t);
  sample(t, Access.absent);
  check(t.observedAfterDestruction == Access.absent, 'withdrawal lost');
  check(t.reason == Stop.senderUnknown && t.destroyed, 'first refusal lost');
  noOutput(t);
}

void destructionBarrier() {
  for (final fact in Access.values) {
    final t = dispatched();
    check(receive(t) && t.finish(t.gesture, marker), 'marker not held');
    final old = t.window(t.gesture)!;
    t.destroy();
    check(!t.holding && t.reason == Stop.destroyed, 'destroy kept marker');
    check(!t.observe(old, Access.readOnly), 'late old measurement accepted');
    check(t.observedAfterDestruction == null, 'inferred post-destroy grant');
    check(t.distribution == issued, 'distribution forgotten');
    sample(t, fact);
    t.destroy();
    check(t.observedAfterDestruction == fact, 'duplicate destroy erased fact');
    noOutput(t);
  }
}

void freshnessBarriers() {
  final t = DeliveryTrace();
  sample(t, Access.absent);
  final early = t.window(t.gesture)!;
  check(t.distributed(t.gesture, issued), 'distribution rejected');
  check(!t.observe(early, Access.readOnly), 'pre-dispatch report accepted');
  check(!receive(t) && t.reason == Stop.staleObservation, 'pre-grant used');
  noOutput(t);

  final u = dispatched();
  check(receive(u), 'setup rejected');
  final old = u.window(u.gesture)!;
  check(u.finish(u.gesture, marker), 'finish rejected');
  check(!u.observe(old, Access.readOnly), 'pre-finish report accepted');
  check(u.present(u.gesture) == null, 'published without fresh report');
  check(u.reason == Stop.staleObservation, 'stale reason lost');
  sample(u, Access.readOnly);
  noOutput(u);
}

void ownerAndReplay() {
  final old = dispatched();
  check(receive(old), 'old setup rejected');
  old.destroy();
  final t = DeliveryTrace();
  final key = t.gesture;
  check(!t.distributed(old.gesture, issued), 'foreign distribution');
  check(t.window(old.gesture) == null, 'foreign report window');
  check(t.distributed(key, issued), 'own distribution rejected');
  check(!t.distributed(key, Distribution.extraModes), 'dispatch replay');
  final stale = t.window(key)!;
  final fresh = t.window(key)!;
  check(
    !t.observe(old.window(old.gesture)!, Access.readOnly),
    'foreign report',
  );
  check(!t.observe(stale, Access.readOnly), 'superseded report');
  check(t.observe(fresh, Access.readOnly), 'current report lost');
  check(
    !t.result(old.gesture, uniqueOwner: yes, sender: yes, provider: yes),
    'foreign result',
  );
  check(receive(t) && !receive(t), 'result not one-shot');
  check(!t.finish(old.gesture, marker), 'foreign finish');
  check(t.finish(key, marker) && !t.finish(key, marker), 'finish not one-shot');
  sample(t, Access.readOnly);
  check(t.present(old.gesture) == null && t.holding, 'foreign publication');
  check(t.present(key) == marker && !t.holding, 'own marker not shown');
  check(t.present(key) == null && t.stage == AppStage.presented, 'shown twice');
  noOutput(old);
}

void lostAccessCannotRevive() {
  for (final fact in Access.values.where((v) => v != Access.readOnly)) {
    for (final held in [false, true]) {
      final t = dispatched();
      check(receive(t), 'setup rejected');
      if (held) check(t.finish(t.gesture, marker), 'marker not held');
      sample(t, fact);
      check(!t.holding && t.reason == Stop.access, 'loss kept app eligibility');
      sample(t, Access.readOnly);
      noOutput(t);
    }
  }
}

enum Cut { beforeDispatch, beforeResult, beforeFinish, beforePresentation }

enum Interruption { destroy, cancel }

void contradictionIsSticky() {
  for (final fact in [
    Access.readUnqualified,
    Access.readOnly,
    Access.writable,
    Access.persistent,
  ]) {
    final t = DeliveryTrace();
    sample(t, fact);
    check(t.distributed(t.gesture, issued), 'distribution fact lost');
    sample(t, Access.readOnly);
    check(t.reason == Stop.unattributedAccess, 'unattributed access lost');
    check(!receive(t), 'prior access hidden by new grant: $fact');
    noOutput(t);
  }
  for (final fact in Access.values.where((v) => v != Access.readOnly)) {
    final t = dispatched();
    sample(t, fact);
    sample(t, Access.readOnly);
    check(t.reason == Stop.access, 'scope loss lost');
    check(!receive(t), 'negative observation replaced before result: $fact');
    noOutput(t);
  }
}

typedef Facts = (Evidence, Evidence, Evidence, Distribution?);
typedef Timing = (Cut?, Interruption?);

Iterable<Facts> facts() sync* {
  for (final owner in Evidence.values) {
    for (final sender in Evidence.values) {
      for (final provider in Evidence.values) {
        for (final grant in <Distribution?>[null, ...Distribution.values]) {
          yield (owner, sender, provider, grant);
        }
      }
    }
  }
}

Iterable<Timing> timings() sync* {
  yield (null, null);
  for (final cut in Cut.values) {
    for (final action in Interruption.values) {
      yield (cut, action);
    }
  }
}

typedef Outcome = ({bool read, bool staged, bool presented});

Outcome scenario(Facts facts, Timing timing, Access? before, Access? after) {
  final (owner, sender, provider, grant) = facts;
  final (cut, action) = timing;
  final t = DeliveryTrace();
  final key = t.gesture;
  void interrupt(Cut when) {
    if (cut != when) return;
    if (action == Interruption.destroy) {
      t.destroy();
    } else {
      t.cancel();
    }
  }

  interrupt(Cut.beforeDispatch);
  if (grant != null) check(t.distributed(key, grant), 'distribution');
  if (before != null) sample(t, before);
  interrupt(Cut.beforeResult);
  final read = t.result(
    key,
    uniqueOwner: owner,
    sender: sender,
    provider: provider,
  );
  interrupt(Cut.beforeFinish);
  // Force even a refused late callback down the same path.
  final staged = t.finish(key, marker);
  interrupt(Cut.beforePresentation);
  if (after != null) sample(t, after);
  final delivered = t.present(key);
  check(!t.holding && t.present(key) == null, 'duplicate marker');
  check(t.distribution == grant && t.last == (after ?? before), 'OS history');
  check(t.destroyed == (action == Interruption.destroy), 'component history');
  final later = after ?? (cut == Cut.beforeDispatch ? before : null);
  check(
    t.observedAfterDestruction == (t.destroyed ? later : null),
    'stale or missing post-destroy evidence',
  );
  if (delivered == null) noOutput(t);
  return (read: read, staged: staged, presented: delivered == marker);
}

void cartesianTrace() {
  var cases = 0, reads = 0, held = 0, shown = 0;
  final samples = <Access?>[null, ...Access.values];
  for (final input in facts()) {
    final trusted = input == (yes, yes, yes, issued);
    for (final timing in timings()) {
      final (cut, _) = timing;
      for (final before in samples) {
        final eligible = trusted && before == Access.readOnly;
        for (final after in samples) {
          cases++;
          final outcome = scenario(input, timing, before, after);
          final expected = (
            read:
                eligible &&
                cut != Cut.beforeDispatch &&
                cut != Cut.beforeResult,
            staged: eligible && (cut == null || cut == Cut.beforePresentation),
            presented: eligible && cut == null && after == Access.readOnly,
          );
          if (outcome != expected) {
            throw StateError(
              '$input $timing $before/$after: $outcome != $expected',
            );
          }
          if (outcome.read) reads++;
          if (outcome.staged) held++;
          if (outcome.presented) shown++;
        }
      }
    }
  }
  check(
    cases == 47628 && reads == 35 && held == 21 && shown == 1,
    'matrix coverage',
  );
  print(
    'matrix: $cases traces, $reads simulated reads, $held staged, $shown shown',
  );
}

void main() {
  contradictionIsSticky();
  unknownSender();
  destructionBarrier();
  freshnessBarriers();
  ownerAndReplay();
  lostAccessCannotRevive();
  cartesianTrace();
  print(
    'PASS: synthetic marker only; no OS, provider, file, Flutter or UI calls.',
  );
}

// Test-only executable. No app registration. The sole child is the fixed,
// precompiled synthetic JVM peer in the private review package.
import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:tianxuan_flutter_ui/tianxuan_flutter_ui.dart';

import 'android_picker.dart';
import 'single_file.dart';
import 'support/memory_files.dart';

const _codec = StandardMethodCodec();
const _name = 'top.wkbin.tianxuan.review/selectedText.v1';
const _step = Duration(seconds: 5);
const _exit = Duration(seconds: 3);

ByteData _view(List<int> bytes) => ByteData.sublistView(
  Uint8List.fromList([0x5a, ...bytes, 0xa5]),
  1,
  1 + bytes.length,
);

ByteData _binding(int id) => _codec.encodeSuccessEnvelope(
  Uint8List.sublistView(
    ByteData(5)
      ..setUint8(0, 1)
      ..setUint32(1, id),
  ),
);

TestDefaultBinaryMessenger _messenger(
  Future<ByteData?> Function(ByteData) handler,
) =>
    TestDefaultBinaryMessenger(
        TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger,
      )
      ..allMessagesHandler = (name, _, data) {
        if (name != _name || data == null || data.lengthInBytes > 64) {
          throw StateError('Unexpected call');
        }
        return handler(data);
      };

final class _Call {
  _Call(this.data);
  final ByteData data;
  final reply = Completer<ByteData?>();
}

/// Test framing is separate from channel bytes. Input is 1 length + the exact
/// call. Output is 1 test ordinal + 4 length + the unchanged codec reply.
final class _Pipe {
  _Pipe(this.child) {
    deadline = Timer(const Duration(seconds: 30), () {
      child.kill(ProcessSignal.sigkill);
    });
    output = StreamIterator(child.stdout);
    errors = child.stderr.fold<int>(0, (n, bytes) => n + bytes.length);
    messenger = _messenger((data) {
      if (calls.length >= 28) throw StateError('Too many calls');
      final call = _Call(data);
      calls.add(call);
      return call.reply.future;
    });
  }

  static Future<_Pipe> start() async => _Pipe(
    await Process.start(
      '/usr/bin/java',
      const [
        '-XX:-UsePerfData',
        '-XX:+DisableAttachMechanism',
        '-Xmx128m',
        '-Djava.io.tmpdir=bridge-jvm',
        '-cp',
        'bridge-jvm/classes:bridge-jvm/flutter.jar',
        'top.wkbin.tianxuan.review.picker.PickerLoopback',
      ],
      includeParentEnvironment: false,
      runInShell: false,
    ),
  );

  final Process child;
  late final TestDefaultBinaryMessenger messenger;
  late final Timer deadline;
  late final StreamIterator<List<int>> output;
  late final Future<int> errors;
  final calls = <_Call>[];
  List<int> _chunk = const [];
  int _offset = 0;
  int _written = 0;
  int _received = 0;
  int _bytes = 0;
  bool _exited = false;

  Future<ByteData> _take(int count) async {
    _bytes += count;
    if (count < 0 ||
        count > singleFileLimit + 15 ||
        _bytes > singleFileLimit + 2048) {
      throw StateError('Oversized transcript');
    }
    final data = Uint8List(count + 2);
    var used = 0;
    while (used < count) {
      if (_offset == _chunk.length) {
        if (!await output.moveNext().timeout(_step))
          throw StateError('Short transcript');
        _offset = 0;
        _chunk = output.current;
      }
      final size = (_chunk.length - _offset).clamp(0, count - used);
      data.setRange(1 + used, 1 + used + size, _chunk, _offset);
      used += size;
      _offset += size;
    }
    // Exercise nonzero platform buffer offsets, not just fresh allocations.
    return ByteData.sublistView(data, 1, count + 1);
  }

  Future<ByteData> receive(int ordinal, {bool hold = false}) async {
    while (_written < calls.length) {
      final bytes = Uint8List.sublistView(calls[_written++].data);
      child.stdin.add([bytes.length, ...bytes]);
    }
    await child.stdin.flush().timeout(_step);
    final header = await _take(5);
    expect(header.getUint8(0), ordinal);
    final size = header.getUint32(1);
    if (ordinal == 0) {
      expect(size, 0);
      return ByteData(0);
    }
    expect(ordinal, ++_received);
    expect(size, greaterThan(0));
    final frame = await _take(size);
    if (!hold) calls[ordinal - 1].reply.complete(frame);
    return frame;
  }

  Future<void> finish() async {
    expect(_written, 28);
    expect(_received, 28);
    expect(calls.fold<int>(0, (n, c) => n + c.data.lengthInBytes), 807);
    expect(_bytes, singleFileLimit + 428);
    expect(calls.every((c) => c.reply.isCompleted), isTrue);
    await child.stdin.close().timeout(_exit);
    expect(await child.exitCode.timeout(_exit), 0);
    _exited = true;
    expect(await errors.timeout(_exit), 0);
    expect(_offset, _chunk.length);
    expect(await output.moveNext().timeout(_exit), isFalse);
    expect(messenger.pendingMessageCount, 0);
  }

  Future<void> dispose() async {
    deadline.cancel();
    if (!_exited) {
      child.kill(ProcessSignal.sigkill);
      try {
        await child.stdin.close().timeout(_exit);
      } on IOException {
        // Broken pipe after stopping this child.
      }
    }
    for (final call in calls) {
      if (!call.reply.isCompleted) call.reply.complete(null);
    }
    await child.exitCode.timeout(_exit);
    await output.cancel().timeout(_exit);
    await errors.timeout(_exit);
  }
}

Future<String> _text(SingleFileSnapshot? value) async => (await value!.open(
  SingleFileSnapshot.project,
  SingleFileSnapshot.name,
)).text;

Future<Object?> _begin(ChannelPicker picker, [SelectionRound? round]) =>
    (round ?? SelectionRound())
        .receive(picker, current: () => true)
        .then<Object?>(
          (snapshot) => snapshot,
          onError: (Object error) => error,
        );

Future<void> _turn() => Future<void>.delayed(Duration.zero);

Future<void> _rest(_Pipe pipe, ChannelPicker picker) async {
  final round = SelectionRound();
  final sent = _begin(picker, round);
  await pipe.receive(6);
  await _turn();
  final held = await pipe.receive(7, hold: true);
  expect(
    PickWire.requireReply((attachment: 1, request: 3), held).bytes,
    utf8.encode('already sent'),
  );
  round.cancel();
  expect(await sent, isNull);
  final ack = await pipe.receive(8);
  expect(_codec.decodeEnvelope(ack), isFalse);
  expect(await picker.cancellation, CancelReceipt.missed);

  Future<Object?> read(int index) async {
    final result = _begin(picker);
    await pipe.receive(index);
    await _turn();
    if (index == 9) {
      pipe.calls[6].reply.complete(held);
      await _turn();
      expect(picker.busy, isTrue);
    }
    await pipe.receive(index + 1);
    return result;
  }

  expect(await read(9), isNull); // Native user cancellation.
  expect(await read(11), SelectionFault.scope);
  expect(await read(13), SelectionFault.limit);
  expect(await read(15), SelectionFault.nonText);
  expect(await read(17), SelectionFault.changed);
  expect(await read(19), SelectionFault.failed);
  final limit = await _text(await read(21) as SingleFileSnapshot);
  expect(limit.length, singleFileLimit);
  for (var i = 0; i < limit.length; i++) {
    if (limit.codeUnitAt(i) != 97) fail('Body mismatch at $i');
  }
  expect(await read(23), isNull); // Native detach.
  expect(await _text(await read(25) as SingleFileSnapshot), isEmpty);
  picker.dispose();
  picker = ChannelPicker(pipe.messenger);
  try {
    expect(await _text(await read(27) as SingleFileSnapshot), 'next');
    expect(picker.busy, isFalse);
    await _turn();
    await pipe.finish();
  } finally {
    picker.dispose();
  }
}

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();
  testWidgets(
    'real Flutter tap -> JVM channel -> cancel, late result, read-only editor and cleanup',
    (tester) async {
      final pipe = (await tester.runAsync(_Pipe.start))!;
      final picker = ChannelPicker(pipe.messenger);
      final memory = MemoryFiles();
      final work = WorkspaceController(project: 'demo', files: memory);
      final tap = find.byKey(const ValueKey('single.choose'));
      Future<void> step(int index) async {
        final wire = await tester.runAsync(() => pipe.receive(index));
        expect(wire, isNotNull);
        await tester.pumpAndSettle();
      }

      try {
        await work.open('a.txt');
        const before = TextEditingValue(
          text: 'unsaved',
          selection: TextSelection(baseOffset: 1, extentOffset: 3),
        );
        work.current!.text.value = before;
        await tester.pumpWidget(
          MaterialApp(
            home: Scaffold(
              body: Column(
                children: [
                  SingleFileButton(owner: work, picker: picker),
                  Expanded(child: IdeShell(controller: work)),
                ],
              ),
            ),
          ),
        );
        await tester.pumpAndSettle();
        expect(pipe.calls, isEmpty);
        await tester.tap(tap);
        await tester.pumpAndSettle();
        await step(1);
        await step(0); // JVM has read and closed, but UI delivery is queued.
        expect(picker.busy, isTrue);
        await tester.tap(tap);
        await tester.pumpAndSettle();
        expect(picker.busy, isFalse);
        await step(2);
        await step(3);
        expect(await picker.cancellation, CancelReceipt.matched);
        expect(
          tester.widget<IdeShell>(find.byType(IdeShell)).controller,
          same(work),
        );
        await tester.tap(tap);
        await tester.pumpAndSettle();
        await step(4);
        await step(5);
        final viewer = tester
            .widget<IdeShell>(find.byType(IdeShell))
            .controller;
        expect(viewer, isNot(same(work)));
        expect(viewer.current!.readOnly, isTrue);
        expect(viewer.current!.text.text, '\uFEFF甲🙂\r\n');
        expect(find.byKey(const ValueKey('ide.save')), findsNothing);
        expect(await viewer.save(viewer.current!), isFalse);
        viewer.current!.text.text = 'forbidden';
        expect(viewer.current!.text.text, '\uFEFF甲🙂\r\n');
        await tester.tap(find.byKey(const ValueKey('ide.close')));
        await tester.pumpAndSettle();
        expect(viewer.disposed, isTrue);
        expect(work.current!.text.value, before);
        expect(work.current!.dirty, isTrue);
        expect(memory.reads, 1);
        expect(memory.writes, 0);
        await tester.pumpWidget(const SizedBox.shrink());
        final done = await tester.runAsync(() async {
          await _rest(pipe, picker);
          return true;
        });
        expect(done, isTrue);
      } finally {
        picker.dispose();
        work.dispose();
        await tester.runAsync(pipe.dispose);
      }
    },
    timeout: const Timeout(Duration(seconds: 45)),
  );
  _guardTests();
}

const PickId _id = (attachment: 1, request: 1);

final class _Intercept {
  final calls = <_Call>[];
  late final port = _messenger((data) {
    final call = _Call(data);
    calls.add(call);
    return call.reply.future;
  });
  late final picker = ChannelPicker(port);

  void bind(int index, [int id = 1]) {
    final call = _codec.decodeMethodCall(calls[index].data);
    expect(call.method, 'selectedText.binding.v1');
    expect(call.arguments, isNull);
    calls[index].reply.complete(_binding(id));
  }

  void expectCancel(int read, int cancel) {
    final a = _codec.decodeMethodCall(calls[read].data);
    final b = _codec.decodeMethodCall(calls[cancel].data);
    expect(a.method, 'selectedText.read.v1');
    expect(b.method, 'selectedText.cancel.v1');
    expect(b.arguments, isA<Uint8List>());
    expect(b.arguments, a.arguments);
  }

  void close() {
    picker.dispose();
    for (final call in calls) {
      if (!call.reply.isCompleted) call.reply.complete(null);
    }
  }
}

_Intercept _rig() {
  final rig = _Intercept();
  addTearDown(rig.close);
  return rig;
}

void _guardTests() {
  test('one owner per messenger, no implicit request, no overlap or reuse after disposal', () async {
    final rig = _rig();
    final owner = rig.picker;
    expect(() => ChannelPicker(rig.port), throwsA(SelectionFault.failed));
    expect(rig.calls, isEmpty);
    final pending = _begin(owner);
    expect(await _begin(owner), SelectionFault.failed);
    expect(rig.calls, hasLength(1));
    owner.dispose();
    expect(await pending, isNull);
    expect(await owner.cancellation, CancelReceipt.notSent);
    final next = ChannelPicker(rig.port);
    addTearDown(next.dispose);
    owner.dispose();
    expect(await _begin(owner), SelectionFault.failed);
    final result = _begin(next);
    rig.bind(0, 0xffffffff); // Cancelled owner cannot advance high-water.
    rig.bind(1);
    await _turn();
    expect(rig.calls, hasLength(3));
    PickWire.requireRequest(_id, rig.calls[2].data);
    rig.calls[2].reply.complete(PickWire.reply(_id, PickStatus.cancelled));
    expect(await result, isNull);
    expect(next.busy, isFalse);
  });

  test(
    'inactive workbench before binding reply sends no read and no blind cancel',
    () async {
      final rig = _rig();
      var live = true;
      final round = SelectionRound();
      final result = round.receive(rig.picker, current: () => live);
      live = false;
      rig.bind(0);
      expect(await result, isNull);
      expect(round.expired, isTrue);
      expect(await rig.picker.cancellation, CancelReceipt.notSent);
      expect(rig.calls, hasLength(1));
    },
  );

  test('all short bindings and noncanonical or untrusted envelopes are rejected before read', () async {
    final valid = Uint8List.sublistView(_binding(1));
    final cases = <ByteData>[
      for (var i = 0; i < valid.length; i++) _view(valid.sublist(0, i)),
      for (var i = 0; i < 4; i++) _view(Uint8List.fromList(valid)..[i] ^= 0xff),
      _binding(0),
      _view([...valid, 0]),
      _view([0, 8, 254, 5, 0, ...valid.skip(3)]),
      _view([0, 12, 255, 255, 255, 255, 255, 0]),
      _codec.encodeSuccessEnvelope(true),
      _codec.encodeSuccessEnvelope('1'),
    ];
    for (final frame in cases) {
      var count = 0;
      final client = ChannelPicker(
        _messenger((_) async {
          count++;
          return frame;
        }),
      );
      try {
        expect(await _begin(client), SelectionFault.scope);
        expect(count, 1);
      } finally {
        client.dispose();
      }
    }
  });

  test('null, synchronous failure and engine exception are not empty files or provider messages', () async {
    for (final mode in [0, 1, 2]) {
      final client = ChannelPicker(
        _messenger((_) {
          if (mode == 0) return Future.value();
          if (mode == 1) throw StateError('synthetic secret');
          return Future.error(PlatformException(code: 'not forwarded'));
        }),
      );
      try {
        expect(await _begin(client), SelectionFault.failed);
        expect(client.busy, isFalse);
      } finally {
        client.dispose();
      }
    }
  });

  test('binding rollback cannot reset the serial; a higher epoch may issue one again', () async {
    final rig = _rig();
    for (final (epoch, index, serial) in [
      (4, 0, 1),
      (3, 2, 0),
      (4, 3, 2),
      (0xffffffff, 5, 1),
    ]) {
      final result = _begin(rig.picker);
      rig.bind(index, epoch);
      if (serial == 0) {
        expect(await result, SelectionFault.scope);
        expect(rig.calls, hasLength(index + 1));
      } else {
        await _turn();
        final id = (attachment: epoch, request: serial);
        PickWire.requireRequest(id, rig.calls[index + 1].data);
        rig.calls[index + 1].reply.complete(
          PickWire.reply(id, PickStatus.cancelled),
        );
        expect(await result, isNull);
      }
    }
  });

  test(
    'all 65,535 serials then binding exhaustion with no wrap or duplicate',
    () async {
      var binds = 0;
      var reads = 0;
      var exact = true;
      final port = _messenger((wire) async {
        final call = _codec.decodeMethodCall(wire);
        if (call.method == 'selectedText.binding.v1') {
          binds++;
          return _binding(7);
        }
        final id = (attachment: 7, request: ++reads);
        PickWire.requireRequest(id, wire);
        return PickWire.reply(id, PickStatus.cancelled);
      });
      final owner = ChannelPicker(port);
      addTearDown(owner.dispose);
      for (var i = 1; i <= 0xffff; i++) {
        if (await _begin(owner) != null || reads != i || binds != i) {
          exact = false;
          break;
        }
      }
      expect(exact, isTrue);
      expect(await _begin(owner), SelectionFault.failed);
      expect(binds, 0x10000);
      expect(reads, 0xffff);
    },
    timeout: const Timeout(Duration(seconds: 90)),
  );

  final body = Uint8List.sublistView(
    PickWire.reply(_id, PickStatus.text, utf8.encode('x')),
  );
  for (final (label, frame, wanted) in <(String, ByteData?, SelectionFault)>[
    ('empty platform reply', null, SelectionFault.failed),
    (
      'different binding',
      PickWire.reply((attachment: 2, request: 1), PickStatus.text),
      SelectionFault.scope,
    ),
    (
      'different request',
      PickWire.reply((attachment: 1, request: 2), PickStatus.text),
      SelectionFault.scope,
    ),
    ('forged UTF-8', _view([...body.take(11), 0xff]), SelectionFault.nonText),
    ('NUL', _view([...body.take(11), 0]), SelectionFault.nonText),
    (
      'failure carrying body',
      _view(Uint8List.fromList(body)..[10] = 6),
      SelectionFault.scope,
    ),
    ('trailing bytes', _view([...body, 0]), SelectionFault.scope),
    ('oversize frame', ByteData(singleFileLimit + 16), SelectionFault.scope),
    (
      'platform error envelope',
      _codec.encodeErrorEnvelope(
        code: 'redact',
        message: 'omit',
        details: null,
      ),
      SelectionFault.scope,
    ),
  ]) {
    test('fail closed and cancel only original ID: $label', () async {
      final rig = _rig();
      final result = _begin(rig.picker);
      rig.bind(0);
      await _turn();
      rig.calls[1].reply.complete(frame);
      expect(await result, wanted);
      expect(rig.calls, hasLength(3));
      rig.expectCancel(1, 2);
      rig.calls[2].reply.complete(_codec.encodeSuccessEnvelope(false));
      expect(await rig.picker.cancellation, CancelReceipt.missed);
      expect(rig.picker.busy, isFalse);
    });
  }

  test(
    'absent or malformed cancel receipt never revives a late successful read',
    () async {
      for (final ack in <ByteData?>[
        null,
        ByteData(0),
        _view([0]),
        _view([0, 0]),
        _view([0, 1, 0]),
        _view([1, 1]),
        _codec.encodeSuccessEnvelope(1),
        _codec.encodeSuccessEnvelope('true'),
      ]) {
        final rig = _rig();
        final round = SelectionRound();
        final result = _begin(rig.picker, round);
        rig.bind(0);
        await _turn();
        round.cancel();
        round.cancel();
        expect(await result, isNull);
        rig.expectCancel(1, 2);
        rig.calls[2].reply.complete(ack);
        expect(await rig.picker.cancellation, CancelReceipt.unknown);
        rig.calls[1].reply.complete(_view(body));
        await _turn();
        expect(rig.port.pendingMessageCount, 0);
        expect(rig.picker.busy, isFalse);
        expect(rig.calls, hasLength(3));
      }
    },
  );

  test('dispose during read sends one cancel; stale reply and ACK do not affect the next owner', () async {
    final rig = _rig();
    final old = _begin(rig.picker);
    rig.bind(0);
    await _turn();
    rig.picker.dispose();
    rig.picker.dispose();
    expect(await old, isNull);
    rig.expectCancel(1, 2);
    final next = ChannelPicker(rig.port);
    addTearDown(next.dispose);
    final fresh = _begin(next);
    rig.bind(3);
    await _turn();
    const id = (attachment: 1, request: 2);
    PickWire.requireRequest(id, rig.calls[4].data);
    rig.calls[2].reply.complete(_codec.encodeSuccessEnvelope(true));
    rig.calls[1].reply.complete(_view(body));
    await _turn();
    expect(next.busy, isTrue);
    expect(await next.cancellation, CancelReceipt.notSent);
    rig.calls[4].reply.complete(
      PickWire.reply(id, PickStatus.text, utf8.encode('good')),
    );
    expect(await _text(await fresh as SingleFileSnapshot), 'good');
    expect(rig.calls, hasLength(5));
  });

  testWidgets(
    'binding deadline releases owner without sending an unidentified cancellation',
    (tester) async {
      final rig = _rig();
      final result = _begin(rig.picker);
      await tester.pump(const Duration(seconds: 125));
      expect(await result, SelectionFault.failed);
      expect(await rig.picker.cancellation, CancelReceipt.notSent);
      rig.bind(0);
      await tester.pump();
      expect(rig.calls, hasLength(1));
      expect(rig.port.pendingMessageCount, 0);
    },
  );

  testWidgets(
    'read deadline cancels once and expires ACK independently, late bytes stay inert',
    (tester) async {
      final rig = _rig();
      final result = _begin(rig.picker);
      rig.bind(0);
      await tester.pump(const Duration(seconds: 124));
      expect(rig.picker.busy, isTrue);
      await tester.pump(const Duration(seconds: 1));
      expect(await result, SelectionFault.failed);
      rig.expectCancel(1, 2);
      await tester.pump(const Duration(seconds: 3));
      expect(await rig.picker.cancellation, CancelReceipt.unknown);
      rig.calls[1].reply.complete(_view(body));
      rig.calls[2].reply.complete(_codec.encodeSuccessEnvelope(true));
      await tester.pump();
      expect(rig.picker.busy, isFalse);
      expect(await rig.picker.cancellation, CancelReceipt.unknown);
      expect(rig.port.pendingMessageCount, 0);
    },
  );

  testWidgets(
    'dirty draft ABA sends exact cancel and suppresses a valid late response',
    (tester) async {
      final rig = _rig();
      final files = MemoryFiles();
      final work = WorkspaceController(project: 'demo', files: files);
      addTearDown(work.dispose);
      await work.open('a.txt');
      work.current!.text.text = 'draft';
      await tester.pumpWidget(
        MaterialApp(
          home: Scaffold(
            body: SingleFileButton(owner: work, picker: rig.picker),
          ),
        ),
      );
      await tester.tap(find.byKey(const ValueKey('single.choose')));
      rig.bind(0);
      await tester.pump();
      work.current!.text.text = 'other';
      work.current!.text.text = 'draft';
      rig.expectCancel(1, 2);
      rig.calls[1].reply.complete(_view(body));
      rig.calls[2].reply.complete(_codec.encodeSuccessEnvelope(false));
      await tester.pumpAndSettle();
      expect(find.byType(IdeShell), findsNothing);
      expect(work.current!.text.text, 'draft');
      expect(work.current!.dirty, isTrue);
      expect(files.writes, 0);
      expect(await rig.picker.cancellation, CancelReceipt.missed);
      expect(rig.port.pendingMessageCount, 0);
    },
  );
}

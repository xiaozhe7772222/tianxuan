// Only synthetic application/activity IDs, Android-shaped results and bytes.
import 'dart:async';
import 'dart:convert';

import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:tianxuan_flutter_ui/src/syntax_editing.dart';
import 'package:tianxuan_flutter_ui/src/syntax_lexer.dart';
import 'package:tianxuan_flutter_ui/tianxuan_flutter_ui.dart';

import 'android_picker.dart';
import 'single_file.dart';
import 'support/memory_files.dart';

// Lossless stdout of AndroidPickerCodecTest. Hex prefix + N copies of 0x61.
const _jvm = '''
request 071473656c6563746564546578742e726561642e7631080701010203041234 0
status0 0008080101020304123400 0
status1 0008080101020304123401 0
status2 0008080101020304123402 0
status3 0008080101020304123403 0
status4 0008080101020304123404 0
status5 0008080101020304123405 0
status6 0008080101020304123406 0
utf8 0008140101020304123400efbbbfe794b2f09f99820d0a 0
fill245 0008fd0101020304123400 245
fill246 0008fefe000101020304123400 246
fill65527 0008feffff0101020304123400 65527
fill65528 0008ff000001000101020304123400 65528
fill4194304 0008ff080040000101020304123400 4194304
''';

const PickId _id = (attachment: 0x01020304, request: 0x1234);
ByteData _wire(List<int> bytes) =>
    ByteData.sublistView(Uint8List.fromList(bytes));
Uint8List _list(ByteData value) => Uint8List.sublistView(value);

final class _Source implements SelectedInput {
  _Source(this.bytes);
  _Source.text(String text) : this(utf8.encode(text));
  final Uint8List bytes;
  int opens = 0;
  int closes = 0;
  int offset = 0;
  final requests = <int>[];
  Future<Uint8List?> Function()? waitRead;
  Future<void> Function()? waitClose;
  Future<SelectedInput> Function()? waitOpen;
  final closed = Completer<void>();

  SyntheticResult result({
    String? uri = 'content://test.invalid/document/one',
    int? flags = 1,
    bool? clip = false,
    bool? stream = false,
    bool? document = true,
    bool? tree = false,
    bool? openable = true,
    bool? local = true,
    String? type = 'text/plain',
    int? length,
  }) => SyntheticResult(
    data: uri == null ? null : Uri.parse(uri),
    returnedFlags: flags,
    hasClipData: clip,
    hasExtraStream: stream,
    isDocument: document,
    isTree: tree,
    openable: openable,
    localSourceConfirmed: local,
    mime: type,
    declaredBytes: length,
    open: () async {
      opens++;
      if (waitOpen != null) return waitOpen!();
      return this;
    },
  );

  @override
  Future<Uint8List?> next(int maxBytes) async {
    requests.add(maxBytes);
    if (waitRead != null) return waitRead!();
    if (offset == bytes.length) return null;
    final start = offset;
    offset += (bytes.length - start).clamp(1, maxBytes);
    return Uint8List.sublistView(bytes, start, offset);
  }

  @override
  Future<void> close() async {
    closes++;
    closed.complete();
    await waitClose?.call();
  }
}

Future<SingleFileSnapshot?> _begin(
  AndroidPickerReview host, [
  SelectionRound? round,
]) => (round ?? SelectionRound()).receive(host, current: () => true);

Future<SingleFileSnapshot?> _accept(SyntheticResult? result, {int code = -1}) {
  final host = AndroidPickerReview();
  final activity = host.attach();
  final response = _begin(host);
  expect(
    host.onResult(activity, host.pending!.id.request, code, result),
    isTrue,
  );
  return response;
}

Future<String> _read(SingleFileSnapshot? snapshot) async =>
    (await snapshot!.open(
      SingleFileSnapshot.project,
      SingleFileSnapshot.name,
    )).text;

void main() {
  for (final line in _jvm.trim().split('\n')) {
    final fields = line.split(' ');
    final name = fields[0];
    final hex = fields[1];
    final repeat = int.parse(fields[2]);
    test('JVM > Dart > JVM exact vector: $name', () {
      final expected = Uint8List(hex.length ~/ 2 + repeat);
      for (var i = 0; i < hex.length; i += 2) {
        expected[i ~/ 2] = int.parse(hex.substring(i, i + 2), radix: 16);
      }
      expected.fillRange(hex.length ~/ 2, expected.length, 0x61);
      final incoming = ByteData.sublistView(expected);
      final ByteData actual;
      if (name == 'request') {
        PickWire.requireRequest(_id, incoming);
        actual = PickWire.request(_id);
      } else {
        final decoded = PickWire.requireReply(_id, incoming);
        if (name.startsWith('status')) {
          expect(decoded.status.code, int.parse(name.substring(6)));
          expect(decoded.bytes, isEmpty);
        } else if (name == 'utf8') {
          expect(decoded.bytes, utf8.encode('\uFEFF甲🙂\r\n'));
        } else {
          expect(decoded.bytes.length, repeat);
        }
        actual = PickWire.reply(_id, decoded.status, decoded.bytes);
      }
      expect(actual.lengthInBytes, expected.length);
      for (var i = 0; i < expected.length; i++) {
        if (actual.getUint8(i) != expected[i]) fail('byte mismatch at $i');
      }
    });
  }

  test('method is exact; no path, method substitution, extra args or trailing bytes', () {
    final valid = _list(PickWire.request(_id));
    for (var i = 0; i < valid.length; i++) {
      final next = Uint8List.fromList(valid);
      next[i] ^= 1;
      expect(
        () => PickWire.requireRequest(_id, _wire(next)),
        throwsA(SelectionFault.scope),
      );
    }
    for (final value in [
      _wire([...valid, 0]),
      _wire(valid.sublist(1)),
      const StandardMethodCodec().encodeMethodCall(
        const MethodCall('selectedText.read.v1', {'path': 'must reject'}),
      ),
    ]) {
      expect(
        () => PickWire.requireRequest(_id, value),
        throwsA(SelectionFault.scope),
      );
    }
  });

  test(
    'attachment and request IDs are positive and never truncated to fit',
    () {
      for (final id in [
        (attachment: 0, request: 1),
        (attachment: -1, request: 1),
        (attachment: 0x100000000, request: 1),
        (attachment: 1, request: 0),
        (attachment: 1, request: -1),
        (attachment: 1, request: 0x10000),
      ]) {
        expect(() => PickWire.request(id), throwsA(SelectionFault.scope));
      }
      const max = (attachment: 0xffffffff, request: 0xffff);
      PickWire.requireRequest(max, PickWire.request(max));
    },
  );

  test(
    'wrong epoch/code, status, version and every truncation fail closed',
    () {
      final valid = _list(
        PickWire.reply(_id, PickStatus.text, utf8.encode('abc')),
      );
      for (var i = 0; i < valid.length; i++) {
        expect(
          () => PickWire.requireReply(_id, _wire(valid.sublist(0, i))),
          throwsA(SelectionFault.scope),
        );
      }
      for (var i = 0; i < 11; i++) {
        final value = Uint8List.fromList(valid);
        value[i] ^= 0xff;
        expect(
          () => PickWire.requireReply(_id, _wire(value)),
          throwsA(SelectionFault.scope),
        );
      }
    },
  );

  test(
    'reject trailing bytes even if StandardMethodCodec consumes a valid prefix',
    () {
      final valid = _list(
        PickWire.reply(_id, PickStatus.text, utf8.encode('abc')),
      );
      final extra = _wire([...valid, 0]);
      expect(
        const StandardMethodCodec().decodeEnvelope(extra),
        isA<Uint8List>(),
      );
      expect(
        () => PickWire.requireReply(_id, extra),
        throwsA(SelectionFault.scope),
      );
      final sliced = ByteData.sublistView(
        Uint8List.fromList([4, ...valid, 7]),
        1,
        valid.length + 1,
      );
      expect(PickWire.requireReply(_id, sliced).bytes, [97, 98, 99]);
    },
  );

  test(
    'reject non-byte types and noncanonical lengths before generic decoding',
    () {
      final header = _list(PickWire.reply(_id, PickStatus.text)).sublist(3);
      for (final bytes in [
        [0, 8, 254, 8, 0, ...header],
        [0, 8, 255, 8, 0, 0, 0, ...header],
        [0, 12, 255, 0xff, 0xff, 0xff, 0xff, ...header],
        [0, 8, 255, 0xff, 0xff, 0xff, 0xff, ...header],
        [0, 13, 1, ...header],
      ]) {
        expect(
          () => PickWire.requireReply(_id, _wire(bytes)),
          throwsA(SelectionFault.scope),
        );
      }
    },
  );

  test('non-success status never carries text; no malformed UTF-8 or NUL crosses either guard', () {
    for (final status in PickStatus.values.where((s) => s != PickStatus.text)) {
      expect(
        () => PickWire.reply(_id, status, utf8.encode('leak')),
        throwsA(SelectionFault.scope),
      );
      final forged = _list(
        PickWire.reply(_id, PickStatus.text, utf8.encode('x')),
      );
      forged[10] = status.code;
      expect(
        () => PickWire.requireReply(_id, _wire(forged)),
        throwsA(SelectionFault.scope),
      );
    }
    for (final byte in [0, 0xff, 0xc0, 0x80]) {
      expect(
        () => PickWire.reply(_id, PickStatus.text, Uint8List.fromList([byte])),
        throwsA(SelectionFault.nonText),
      );
      final forged = _list(
        PickWire.reply(_id, PickStatus.text, utf8.encode('a')),
      );
      forged[11] = byte;
      expect(
        () => PickWire.requireReply(_id, _wire(forged)),
        throwsA(SelectionFault.nonText),
      );
    }
    expect(
      () =>
          PickWire.reply(_id, PickStatus.text, Uint8List(singleFileLimit + 1)),
      throwsA(SelectionFault.limit),
    );
    expect(
      () => PickWire.requireReply(_id, ByteData(singleFileLimit + 16)),
      throwsA(SelectionFault.scope),
    );
  });

  test(
    'attachment is inert; a single gesture creates exactly the narrow plan',
    () async {
      final host = AndroidPickerReview();
      expect(host.pending, isNull);
      await expectLater(_begin(host), throwsA(SelectionFault.failed));
      final activity = host.attach();
      expect(host.pending, isNull);
      final selected = _begin(host);
      final plan = host.pending!;
      expect(plan.id, (attachment: 1, request: 1));
      expect(plan.action, 'android.intent.action.GET_CONTENT');
      expect(plan.category, 'android.intent.category.OPENABLE');
      expect(plan.mime, 'text/*');
      expect(plan.flags, 0);
      expect(plan.extras, {
        'android.intent.extra.LOCAL_ONLY': true,
        'android.intent.extra.ALLOW_MULTIPLE': false,
      });
      expect(() => plan.extras.clear(), throwsUnsupportedError);
      await expectLater(_begin(host), throwsA(SelectionFault.failed));
      expect(host.pending, same(plan));
      expect(host.onResult(activity, plan.id.request, 0, null), isTrue);
      expect(await selected, isNull);
      expect(host.pending, isNull);
    },
  );

  test('cancellation ignores even attached data; unknown codes and missing data are not success', () async {
    final source = _Source.text('no');
    expect(await _accept(source.result(), code: 0), isNull);
    await expectLater(
      _accept(source.result(), code: 12),
      throwsA(SelectionFault.scope),
    );
    await expectLater(_accept(null), throwsA(SelectionFault.scope));
    expect(source.opens, 0);
  });

  final source = _Source.text('blocked');
  for (final e in {
    'missing data': source.result(uri: null),
    'file URI': source.result(uri: 'file:///document/test'),
    'implicit authority': source.result(uri: 'content:/document/test'),
    'empty authority': source.result(uri: 'content:///document/test'),
    'userinfo': source.result(uri: 'content://user@test.invalid/document/x'),
    'port': source.result(uri: 'content://test.invalid:80/document/x'),
    'query': source.result(uri: 'content://test.invalid/document/x?q'),
    'fragment': source.result(uri: 'content://test.invalid/document/x#frag'),
    'tree URI': source.result(uri: 'content://test.invalid/tree/a/document/x'),
    'no document ID': source.result(uri: 'content://test.invalid/document/'),
    'children': source.result(
      uri: 'content://test.invalid/document/a/children',
    ),
    'grant unknown': source.result(flags: null),
    'no grant': source.result(flags: 0),
    'write grant': source.result(flags: 3),
    'persistable grant': source.result(flags: 65),
    'prefix grant': source.result(flags: 129),
    'unrecognized flag': source.result(flags: 5),
    'ClipData': source.result(clip: true),
    'unknown ClipData': source.result(clip: null),
    'EXTRA_STREAM': source.result(stream: true),
    'unknown EXTRA_STREAM': source.result(stream: null),
    'not a document': source.result(document: false),
    'unknown document': source.result(document: null),
    'tree according to provider': source.result(tree: true),
    'unknown tree': source.result(tree: null),
    'not openable': source.result(openable: false),
    'unknown openability': source.result(openable: null),
    'remote': source.result(local: false),
    'unknown source': source.result(local: null),
    'directory MIME': source.result(type: 'vnd.android.document/directory'),
    'not text': source.result(type: 'application/octet-stream'),
    'wildcard MIME': source.result(type: 'text/*'),
    'unknown MIME': source.result(type: null),
  }.entries) {
    test('reject before opening: ' + e.key, () async {
      await expectLater(_accept(e.value), throwsA(SelectionFault.scope));
      expect(source.opens, 0);
    });
  }

  test('fresh callback accepts one bounded stream only after close; retains BOM and line endings', () async {
    const text = '\uFEFF甲🙂\r\n';
    final source = _Source.text(text);
    final snapshot = await _accept(
      source.result(length: source.bytes.length, type: 'text/x-rust'),
    );
    expect(source.opens, 1);
    expect(source.closes, 1);
    expect(await _read(snapshot), text);
    source.bytes[0] = 0;
    expect(await _read(snapshot), text);
    expect(source.opens, 1);
  });

  test(
    'unknown length accepted up to 4 MiB, plus-one detected before publishing',
    () async {
      for (final extra in [0, 1]) {
        final data = Uint8List(singleFileLimit + extra)
          ..fillRange(0, singleFileLimit + extra, 97);
        final source = _Source(data);
        final result = _accept(source.result());
        if (extra == 0) {
          expect((await _read(await result)).length, singleFileLimit);
        } else {
          await expectLater(result, throwsA(SelectionFault.limit));
        }
        expect(source.offset, singleFileLimit + extra);
        expect(source.requests, [...List.filled(64, 65536), 1]);
        expect(source.closes, 1);
      }
    },
  );

  test('declared overflow, size mismatch, malformed text and failure never publish', () async {
    final over = _Source.text('no');
    await expectLater(
      _accept(over.result(length: singleFileLimit + 1)),
      throwsA(SelectionFault.limit),
    );
    expect(over.opens, 0);
    final changed = _Source.text('aa');
    await expectLater(
      _accept(changed.result(length: 1)),
      throwsA(SelectionFault.changed),
    );
    final broken = _Source(Uint8List.fromList([0xed, 0xa0, 0x80]));
    await expectLater(
      _accept(broken.result()),
      throwsA(SelectionFault.nonText),
    );
    final closeFailure = _Source.text('no')
      ..waitClose = () => throw StateError('synthetic hidden');
    await expectLater(
      _accept(closeFailure.result()),
      throwsA(SelectionFault.failed),
    );
    for (final s in [changed, broken, closeFailure]) {
      expect(s.closes, 1);
    }
  });

  _lifecycleTests();
  _uiTests();
}

void _lifecycleTests() {
  test('lost owner before callback cancels without reading even without a widget rebuild', () async {
    final host = AndroidPickerReview();
    final owner = host.attach();
    var eligible = true;
    final result = SelectionRound().receive(host, current: () => eligible);
    final code = host.pending!.id.request;
    final input = _Source.text('do not open');
    eligible = false;
    expect(host.onResult(owner, code, -1, input.result()), isFalse);
    expect(await result, isNull);
    expect(host.pending, isNull);
    expect(input.opens, 0);
  });

  test(
    'lost owner while opening retires a late stream before the first byte',
    () async {
      final host = AndroidPickerReview();
      final owner = host.attach();
      var eligible = true;
      final started = Completer<void>();
      final deferred = Completer<SelectedInput>();
      final input = _Source.text('do not read')
        ..waitOpen = () {
          started.complete();
          return deferred.future;
        };
      final result = SelectionRound().receive(host, current: () => eligible);
      expect(
        host.onResult(owner, host.pending!.id.request, -1, input.result()),
        isTrue,
      );
      await started.future;
      eligible = false;
      deferred.complete(input);
      await input.closed.future;
      expect(await result, isNull);
      expect(input.requests, isEmpty);
      expect(input.closes, 1);
      expect(host.pending, isNull);
    },
  );
  test('wrong activity, stale code or duplicate must leave the current callback alone', () async {
    final host = AndroidPickerReview();
    final owner = host.attach();
    final foreign = AndroidPickerReview().attach();
    final old = _Source.text('old');
    final first = _begin(host);
    final plan = host.pending!;
    expect(host.onResult(foreign, plan.id.request, -1, old.result()), isFalse);
    expect(host.onResult(owner, 0, -1, old.result()), isFalse);
    expect(host.pending, same(plan));
    expect(host.onResult(owner, plan.id.request, 0, null), isTrue);
    expect(await first, isNull);
    final second = _begin(host);
    final code = host.pending!.id.request;
    expect(code, isNot(plan.id.request));
    expect(host.onResult(owner, plan.id.request, -1, old.result()), isFalse);
    final fresh = _Source.text('new');
    expect(host.onResult(owner, code, -1, fresh.result()), isTrue);
    expect(host.onResult(owner, code, -1, old.result()), isFalse);
    expect(await _read(await second), 'new');
    expect(host.onResult(owner, code, -1, old.result()), isFalse);
    expect(old.opens, 0);
    expect(fresh.opens, 1);
  });

  test(
    'old owner cannot consume or detach a replacement, even with its new code',
    () async {
      final host = AndroidPickerReview();
      final old = host.attach();
      final pending = _begin(host);
      final retired = host.pending!;
      final next = host.attach();
      expect(await pending, isNull);
      final fresh = _begin(host);
      final current = host.pending!;
      expect(current.id.attachment, greaterThan(retired.id.attachment));
      expect(current.id.request, greaterThan(retired.id.request));
      host.detach(old);
      final bad = _Source.text('old');
      expect(host.onResult(old, current.id.request, -1, bad.result()), isFalse);
      expect(
        host.onResult(next, retired.id.request, -1, bad.result()),
        isFalse,
      );
      expect(
        host.onResult(
          next,
          current.id.request,
          -1,
          _Source.text('new').result(),
        ),
        isTrue,
      );
      expect(await _read(await fresh), 'new');
      expect(bad.opens, 0);
    },
  );

  test(
    'cancel before callback never reads; a new request is independent',
    () async {
      final host = AndroidPickerReview();
      final owner = host.attach();
      final round = SelectionRound();
      final first = _begin(host, round);
      final code = host.pending!.id.request;
      round.cancel();
      expect(await first, isNull);
      expect(host.pending, isNull);
      final late = _Source.text('late');
      expect(host.onResult(owner, code, -1, late.result()), isFalse);
      expect(late.opens, 0);
      final next = _begin(host);
      round.cancel();
      expect(
        host.onResult(
          owner,
          host.pending!.id.request,
          -1,
          _Source.text('ok').result(),
        ),
        isTrue,
      );
      expect(await _read(await next), 'ok');
    },
  );

  test(
    'detach during open closes late input without requesting a byte',
    () async {
      final host = AndroidPickerReview();
      final owner = host.attach();
      final started = Completer<void>();
      final delayed = Completer<SelectedInput>();
      final input = _Source.text('late')
        ..waitOpen = () {
          started.complete();
          return delayed.future;
        };
      final selected = _begin(host);
      host.onResult(owner, host.pending!.id.request, -1, input.result());
      await started.future;
      host.detach(owner);
      expect(await selected, isNull);
      delayed.complete(input);
      await input.closed.future;
      expect(input.closes, 1);
      expect(input.requests, isEmpty);
    },
  );

  test('detach while blocked closes once; late bytes cannot replace a subsequent request', () async {
    final host = AndroidPickerReview();
    final owner = host.attach();
    final read = Completer<Uint8List?>();
    final entered = Completer<void>();
    final input = _Source.text('late')
      ..waitRead = () {
        entered.complete();
        return read.future;
      };
    final first = _begin(host);
    host.onResult(owner, host.pending!.id.request, -1, input.result());
    await entered.future;
    final next = host.attach();
    expect(await first, isNull);
    await input.closed.future;
    final second = _begin(host);
    final request = host.pending!;
    read.complete(input.bytes);
    await Future<void>.delayed(Duration.zero);
    expect(host.pending, same(request));
    host.onResult(next, request.id.request, -1, _Source.text('new').result());
    expect(await _read(await second), 'new');
    expect(input.closes, 1);
    expect(input.requests, hasLength(1));
  });

  test(
    'closing is a publication barrier; cancellation here is still terminal',
    () async {
      final host = AndroidPickerReview();
      final owner = host.attach();
      final delay = Completer<void>();
      final source = _Source.text('no')..waitClose = () => delay.future;
      final round = SelectionRound();
      final result = _begin(host, round);
      host.onResult(owner, host.pending!.id.request, -1, source.result());
      await source.closed.future;
      expect(host.pending, isNotNull);
      round.cancel();
      expect(await result, isNull);
      delay.complete();
      await Future<void>.delayed(Duration.zero);
      expect(source.closes, 1);
      expect(host.pending, isNull);
    },
  );

  test(
    'revoking the activity also invalidates an already returned ticket',
    () async {
      final host = AndroidPickerReview();
      final owner = host.attach();
      final round = SelectionRound();
      final result = _begin(host, round);
      host.onResult(
        owner,
        host.pending!.id.request,
        -1,
        _Source.text('snapshot').result(),
      );
      final snapshot = await result;
      expect(round.expired, isFalse);
      host.detach(owner);
      expect(round.expired, isTrue);
      // No live file grant is retained. Already displayed immutable text is not
      // retroactively erased by detaching an activity.
      expect(await _read(snapshot), 'snapshot');
    },
  );
}

void _uiTests() {
  late WorkspaceController original;
  late MemoryFiles memory;
  late AndroidPickerReview host;
  late ActivityAttachment owner;
  late TextEditingValue before;

  Finder key(String name) => find.byKey(ValueKey(name));
  Future<void> tap(WidgetTester tester, String name) async {
    await tester.tap(key(name));
    await tester.pumpAndSettle();
    expect(tester.takeException(), isNull);
  }

  Future<void> mount(WidgetTester tester) async {
    host = AndroidPickerReview();
    owner = host.attach();
    memory = MemoryFiles();
    original = WorkspaceController(project: 'demo', files: memory);
    addTearDown(original.dispose);
    await original.open('a.txt');
    before = const TextEditingValue(
      text: 'not saved',
      selection: TextSelection(baseOffset: 1, extentOffset: 4),
    );
    original.current!.text.value = before;
    await tester.pumpWidget(
      MaterialApp(
        home: Scaffold(
          body: Column(
            children: [
              SingleFileButton(owner: original, picker: host),
              Expanded(child: IdeShell(controller: original)),
            ],
          ),
        ),
      ),
    );
    await tester.pumpAndSettle();
    expect(host.pending, isNull);
  }

  void untouched() {
    expect(original.current!.text.value, before);
    expect(original.current!.dirty, isTrue);
    expect(memory.reads, 1);
    expect(memory.writes, 0);
    expect(memory.data['a.txt'], 'alpha');
  }

  testWidgets(
    '0.1.6 user tap to independent readonly editor preserves syntax controller',
    (tester) async {
      await mount(tester);
      await tap(tester, 'single.choose');
      final source = _Source.text('one two one');
      expect(
        host.onResult(owner, host.pending!.id.request, -1, source.result()),
        isTrue,
      );
      await tester.pumpAndSettle();
      final viewer = tester.widget<IdeShell>(find.byType(IdeShell)).controller;
      final b = viewer.current!;
      expect(viewer, isNot(same(original)));
      expect(b.text, isA<SyntaxEditingController>());
      expect((b.text as SyntaxEditingController).extension, 'txt');
      expect(b.readOnly, isTrue);
      expect(tester.widget<TextField>(key('ide.text')).readOnly, isTrue);
      expect(key('ide.save'), findsNothing);
      expect(await viewer.save(b), isFalse);
      b.text.text = 'forbidden';
      expect(b.text.text, 'one two one');
      await tap(tester, 'ide.inFile');
      await tester.enterText(key('ide.inFile.query'), 'one');
      await tester.pumpAndSettle();
      await tap(tester, 'ide.inFile.next');
      await tap(tester, 'ide.inFile.close');
      expect(
        b.text.selection,
        const TextSelection(baseOffset: 8, extentOffset: 11),
      );
      await tap(tester, 'ide.close');
      expect(viewer.disposed, isTrue);
      expect(source.opens, 1);
      expect(source.closes, 1);
      expect(key('ide.save'), findsOneWidget);
      untouched();
    },
  );

  testWidgets(
    'second tap cancels before Android callback, not just before display',
    (tester) async {
      await mount(tester);
      await tap(tester, 'single.choose');
      final code = host.pending!.id.request;
      await tap(tester, 'single.choose');
      expect(host.pending, isNull);
      final late = _Source.text('late');
      expect(host.onResult(owner, code, -1, late.result()), isFalse);
      await tester.pumpAndSettle();
      expect(late.opens, 0);
      expect(key('ide.save'), findsOneWidget);
      untouched();
    },
  );

  testWidgets(
    'dirty draft ABA invalidates native-shaped request before any read',
    (tester) async {
      await mount(tester);
      await tap(tester, 'single.choose');
      final code = host.pending!.id.request;
      original.current!.text.text = 'changed';
      original.current!.text.value = before;
      final late = _Source.text('late');
      expect(host.onResult(owner, code, -1, late.result()), isFalse);
      await tester.pumpAndSettle();
      expect(late.opens, 0);
      untouched();
    },
  );

  testWidgets('detached loop and invalid payload cannot replace a live draft', (
    tester,
  ) async {
    await mount(tester);
    await tap(tester, 'single.choose');
    final old = owner;
    final code = host.pending!.id.request;
    owner = host.attach();
    await tester.pumpAndSettle();
    expect(host.onResult(old, code, -1, _Source.text('old').result()), isFalse);
    await tap(tester, 'single.choose');
    final bad = _Source(Uint8List.fromList([0xff]));
    host.onResult(owner, host.pending!.id.request, -1, bad.result());
    await tester.pumpAndSettle();
    expect(find.text(SelectionFault.nonText.label), findsOneWidget);
    expect(bad.closes, 1);
    untouched();
  });

  test(
    'synthetic highlighting completion does not unpin or alter selection',
    () async {
      const text = 'fn main() {}';
      final snapshot = (await _accept(_Source.text(text).result()))!;
      final work = WorkspaceController(
        project: SingleFileSnapshot.project,
        files: snapshot,
      );
      final done = Completer<SyntaxHighlight?>();
      final session = SyntaxSession(worker: (_, _) => done.future);
      addTearDown(() {
        session.dispose();
        work.dispose();
      });
      await work.open(SingleFileSnapshot.name);
      final editor = work.current!.text as SyntaxEditingController;
      session.follow(editor);
      editor.selection = const TextSelection(baseOffset: 0, extentOffset: 2);
      final value = editor.value;
      expect(editor.status.value, SyntaxStatus.waiting);
      done.complete(SyntaxHighlight(text, 'rs', isDark: false));
      await Future<void>.delayed(Duration.zero);
      expect(editor.status.value, SyntaxStatus.colored);
      editor.text = 'forbidden';
      expect(editor.value, value);
      expect(work.hasUnsaved, isFalse);
    },
  );
}

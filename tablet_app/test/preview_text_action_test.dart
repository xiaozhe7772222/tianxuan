// In-memory UI owners and fake Flutter frames only. Never import app startup.
import 'dart:async';
import 'dart:convert';

import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:tianxuan_flutter_ui/tianxuan_flutter_ui.dart';
import 'package:tianxuan_rewrite/preview_text_action.dart';

const _codec = StandardMethodCodec();
typedef _Id = ({int attachment, int request});

Uint8List _ticket(_Id id) => Uint8List.sublistView(
  ByteData(7)
    ..setUint8(0, 1)
    ..setUint32(1, id.attachment)
    ..setUint16(5, id.request),
);

void _requireRead(_Id expected, ByteData data) {
  final want = _codec.encodeMethodCall(
    MethodCall('selectedText.read.v1', _ticket(expected)),
  );
  expect(
    Uint8List.sublistView(data),
    orderedEquals(Uint8List.sublistView(want)),
  );
}

ByteData _reply(List<int> body, {_Id id = _id, int status = 0}) {
  final payload = Uint8List(8 + body.length)
    ..setAll(0, _ticket(id))
    ..[7] = status
    ..setAll(8, body);
  return _codec.encodeSuccessEnvelope(payload);
}

const _id = (attachment: 73, request: 1);
const _draft = TextEditingValue(
  text: 'local unsaved draft',
  selection: TextSelection(baseOffset: 1, extentOffset: 8),
);
Finder _key(String key) => find.byKey(ValueKey(key));

final class _Memory implements WorkspaceFiles, WorkspaceDocument {
  int lists = 0;
  int reads = 0;
  int writes = 0;

  @override
  Future<DirectorySnapshot> list(String project, String directory) async {
    lists++;
    return DirectorySnapshot(const [
      WorkspaceEntry('a.txt'),
      WorkspaceEntry('b.txt'),
    ]);
  }

  @override
  Future<WorkspaceDocument> open(String project, String path) async {
    reads++;
    return this;
  }

  @override
  String get text => 'demo baseline';

  @override
  Future<WorkspaceDocument> save(String text) async {
    writes++;
    return this;
  }
}

final class _Frame {
  _Frame(this.data);
  final ByteData data;
  final result = Completer<ByteData?>();
}

final class _FakeHost {
  final messages = <_Frame>[];
  late final port =
      TestDefaultBinaryMessenger(
          TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger,
        )
        ..allMessagesHandler = (name, handler, data) {
          expect(name, 'top.wkbin.tianxuan.review/selectedText.v1');
          final msg = _Frame(data!);
          messages.add(msg);
          return msg.result.future;
        };

  void binding(int n, [int epoch = 73]) {
    final call = _codec.decodeMethodCall(messages[n].data);
    expect(call.method, 'selectedText.binding.v1');
    expect(call.arguments, isNull);
    final id = ByteData(5)
      ..setUint8(0, 1)
      ..setUint32(1, epoch);
    messages[n].result.complete(
      _codec.encodeSuccessEnvelope(Uint8List.sublistView(id)),
    );
  }

  void text(int n, [String value = 'one two one', _Id id = _id]) {
    _requireRead(id, messages[n].data);
    messages[n].result.complete(_reply(utf8.encode(value), id: id));
  }

  void ack(int n, [int read = 1]) {
    final cancel = _codec.decodeMethodCall(messages[n].data);
    final origin = _codec.decodeMethodCall(messages[read].data);
    expect(cancel.method, 'selectedText.cancel.v1');
    expect(origin.method, 'selectedText.read.v1');
    expect(cancel.arguments, origin.arguments);
    messages[n].result.complete(_codec.encodeSuccessEnvelope(true));
  }
}

bool _complete(
  PreviewTextGate gate,
  PreviewTextCheck ticket, {
  bool? application = true,
  bool? chooser = true,
  bool? provider = true,
  bool? plugin = true,
  bool? activity = true,
  int? epoch = 73,
}) => gate.complete(
  ticket,
  applicationVerified: application,
  chooserApproved: chooser,
  providerApproved: provider,
  pluginRegistered: plugin,
  activityAttached: activity,
  attachment: epoch,
);

final class _Harness {
  _Harness(this.tester);
  final WidgetTester tester;
  final host = _FakeHost();
  final files = _Memory();
  final active = ValueNotifier<WorkspaceController?>(null);
  late final owner = WorkspaceController(project: 'demo', files: files);
  late final gate = PreviewTextGate(active);

  Future<void> approve([int epoch = 73]) async {
    expect(_complete(gate, gate.begin(host.port)!, epoch: epoch), isTrue);
    await tester.pumpAndSettle();
  }

  Future<void> mount({
    bool enabled = true,
    bool verified = true,
    bool injectGate = true,
    Size size = const Size(1024, 720),
  }) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = size;
    addTearDown(tester.view.resetPhysicalSize);
    addTearDown(tester.view.resetDevicePixelRatio);
    addTearDown(owner.dispose);
    addTearDown(active.dispose);
    addTearDown(gate.dispose);
    tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.resumed);
    await owner.open('a.txt');
    owner.current!.text.value = _draft;
    await show(
      owner,
      enabled: enabled,
      verified: verified,
      injectGate: injectGate,
    );
    expect(host.messages, isEmpty);
  }

  Future<void> show(
    WorkspaceController controller, {
    bool enabled = true,
    _FakeHost? replacement,
    bool verified = true,
    bool injectGate = true,
    PreviewTextGate? other,
  }) async {
    active.value = controller;
    final messenger = (replacement ?? host).port;
    if (enabled && verified && injectGate) {
      expect(_complete(gate, gate.begin(messenger)!), isTrue);
    }
    await tester.pumpWidget(
      MaterialApp(
        theme: ThemeData(
          useMaterial3: true,
          colorSchemeSeed: const Color(0xff374f6b),
        ),
        home: Scaffold(
          body: SafeArea(child: IdeShell(controller: controller)),
          bottomNavigationBar: enabled
              ? SafeArea(
                  top: false,
                  child: Row(
                    children: [
                      PreviewTextAction(
                        owner: active,
                        port: messenger,
                        gate: injectGate ? other ?? gate : null,
                      ),
                    ],
                  ),
                )
              : null,
        ),
      ),
    );
    await tester.pumpAndSettle();
    expect(tester.takeException(), isNull);
  }

  Future<void> tap(String key) async {
    await tester.tap(_key(key));
    await tester.pumpAndSettle();
    expect(tester.takeException(), isNull);
  }

  Future<void> begin() async {
    await tap('preview.pick');
    expect(host.messages, hasLength(1));
    host.binding(0);
    await tester.pumpAndSettle();
    expect(host.messages, hasLength(2));
    _requireRead(_id, host.messages[1].data);
  }

  Future<void> delivered() async {
    host.text(1);
    await tester.pumpAndSettle();
    expect(host.messages, hasLength(3));
    expect(shell, same(owner));
  }

  Future<void> open() async {
    await begin();
    await delivered();
    host.binding(2);
    await tester.pumpAndSettle();
    expect(_key('preview.text'), findsOneWidget);
    expect(find.byType(IdeShell, skipOffstage: false), findsOneWidget);
  }

  Future<void> state(AppLifecycleState state) async {
    tester.binding.handleAppLifecycleStateChanged(state);
    await tester.pump();
  }

  Future<void> detach() async {
    for (final next in [
      AppLifecycleState.inactive,
      AppLifecycleState.hidden,
      AppLifecycleState.paused,
      AppLifecycleState.detached,
    ]) {
      await state(next);
    }
  }

  TextField get field => tester.widget<TextField>(_key('preview.text'));
  TextEditingController get snapshot => field.controller!;
  Future<void> tool(String tooltip) async {
    await tester.tap(find.byTooltip(tooltip));
    await tester.pumpAndSettle();
    expect(tester.takeException(), isNull);
  }

  WorkspaceController get shell =>
      tester.widget<IdeShell>(find.byType(IdeShell)).controller;

  void checkOriginal() {
    expect(shell, same(owner));
    expect(owner.current!.text.value, _draft);
    expect(owner.current!.dirty, isTrue);
    expect(files.reads, 1);
    expect(files.writes, 0);
    expect(_key('preview.text'), findsNothing);
  }

  Future<void> finish() async {
    await tester.pumpWidget(const SizedBox.shrink());
    await tester.pumpAndSettle();
    expect(host.port.pendingMessageCount, 0);
    expect(tester.takeException(), isNull);
  }
}

void main() {
  testWidgets('an uninjected surface sends nothing', (tester) async {
    final h = _Harness(tester);
    await h.mount(enabled: false);
    expect(_key('preview.pick'), findsNothing);
    h.checkOriginal();
    await h.finish();
  });

  testWidgets(
    'one gesture, one read, same binding; viewer cannot edit or save, search remains usable',
    (tester) async {
      final h = _Harness(tester);
      await h.mount();
      expect(find.text('只读打开单个文本文件'), findsOneWidget);
      await h.open();
      final buffer = h.snapshot;
      expect(h.field.readOnly, isTrue);
      expect(find.text('所选文本 · 只读 · UTF-8'), findsOneWidget);
      expect(buffer.text, 'one two one');
      expect(_key('ide.save'), findsNothing);
      expect(_key('ide.restore'), findsNothing);
      buffer.text = 'bad';
      buffer.clear();
      expect(buffer.text, 'one two one');
      await h.tap('preview.text');
      for (final modifier in [
        LogicalKeyboardKey.controlLeft,
        LogicalKeyboardKey.metaLeft,
      ]) {
        await tester.sendKeyDownEvent(modifier);
        await tester.sendKeyEvent(LogicalKeyboardKey.keyS);
        await tester.sendKeyUpEvent(modifier);
      }
      await h.tool('查找（Ctrl+F / ⌘F）');
      await tester.enterText(_key('preview.query'), 'one');
      await tester.pumpAndSettle();
      await h.tool('下一处');
      await h.tool('关闭查找');
      expect(
        buffer.selection,
        const TextSelection(baseOffset: 8, extentOffset: 11),
      );
      await h.tool('关闭只读文本');
      expect(
        find.byKey(const ValueKey('preview.text'), skipOffstage: false),
        findsNothing,
      );
      expect(h.host.messages, hasLength(3));
      h.checkOriginal();
      await h.finish();
    },
  );

  testWidgets(
    'compact picker return before resume waits for foreground and same binding',
    (tester) async {
      final h = _Harness(tester);
      await h.mount(size: const Size(420, 360));
      expect(find.byTooltip('只读打开单个文本文件'), findsOneWidget);
      await h.begin();
      for (final state in [
        AppLifecycleState.inactive,
        AppLifecycleState.hidden,
        AppLifecycleState.paused,
      ]) {
        await h.state(state);
      }
      h.host.text(1, '\uFEFF甲🙂\r\n');
      await tester.pump();
      expect(h.host.messages, hasLength(2));
      h.checkOriginal();
      for (final state in [
        AppLifecycleState.hidden,
        AppLifecycleState.inactive,
        AppLifecycleState.resumed,
      ]) {
        await h.state(state);
      }
      expect(h.host.messages, hasLength(3));
      h.host.binding(2);
      await tester.pumpAndSettle();
      expect(h.snapshot.text, '\uFEFF甲🙂\r\n');
      expect(h.field.readOnly, isTrue);
      await h.tool('关闭只读文本');
      h.checkOriginal();
      await h.finish();
    },
  );

  testWidgets(
    'foreground loss before first binding rejects the whole gesture permanently',
    (tester) async {
      final h = _Harness(tester);
      await h.mount();
      await h.tap('preview.pick');
      await h.state(AppLifecycleState.inactive);
      await h.state(AppLifecycleState.resumed);
      h.host.binding(0);
      await tester.pumpAndSettle();
      expect(h.host.messages, hasLength(1));
      h.checkOriginal();
      await h.finish();
    },
  );

  testWidgets(
    'native detach during read sends one exact cancel; late response never presents',
    (tester) async {
      final h = _Harness(tester);
      await h.mount();
      await h.begin();
      await h.detach();
      expect(h.host.messages, hasLength(3));
      h.host.ack(2);
      await h.state(AppLifecycleState.resumed);
      h.host.text(1, 'not current');
      await tester.pumpAndSettle();
      h.checkOriginal();
      expect(h.host.messages, hasLength(3));
      await h.finish();
    },
  );

  testWidgets(
    'changed native binding refuses a valid old body without rereading',
    (tester) async {
      final h = _Harness(tester);
      await h.mount();
      await h.begin();
      await h.delivered();
      h.host.binding(2, 74);
      await tester.pumpAndSettle();
      h.checkOriginal();
      expect(find.text('只读宿主已切换'), findsOneWidget);
      expect(h.gate.status, PreviewTextAvailability.changing);
      expect(h.host.messages, hasLength(3));
      await h.finish();
    },
  );

  testWidgets('no foreground within five seconds discards held result', (
    tester,
  ) async {
    final h = _Harness(tester);
    await h.mount();
    await h.begin();
    await h.state(AppLifecycleState.inactive);
    h.host.text(1);
    await tester.pump();
    await tester.pump(const Duration(seconds: 5));
    await h.state(AppLifecycleState.resumed);
    await tester.pumpAndSettle();
    expect(h.host.messages, hasLength(2));
    h.checkOriginal();
    await h.finish();
  });

  testWidgets(
    'stale positive binding cannot publish after a second focus transition',
    (tester) async {
      final h = _Harness(tester);
      await h.mount();
      await h.begin();
      await h.delivered();
      await h.state(AppLifecycleState.inactive);
      await h.state(AppLifecycleState.resumed);
      h.host.binding(2);
      await tester.pumpAndSettle();
      expect(h.host.messages, hasLength(3));
      h.checkOriginal();
      await h.finish();
    },
  );

  testWidgets(
    'final binding timeout fails closed and does not retry the read',
    (tester) async {
      final h = _Harness(tester);
      await h.mount();
      await h.begin();
      await h.delivered();
      await tester.pump(const Duration(seconds: 3));
      h.host.binding(2);
      await tester.pumpAndSettle();
      expect(h.host.messages, hasLength(3));
      h.checkOriginal();
      await h.finish();
    },
  );

  testWidgets('restoring the same dirty text cannot revive the read', (
    tester,
  ) async {
    final h = _Harness(tester);
    await h.mount();
    await h.begin();
    h.owner.current!.text.text = 'changed';
    h.owner.current!.text.value = _draft;
    expect(h.host.messages, hasLength(3));
    h.host.ack(2);
    h.host.text(1);
    await tester.pumpAndSettle();
    h.checkOriginal();
    await h.finish();
  });

  testWidgets(
    'a second tap cancels once and an old callback cannot cancel a new gesture',
    (tester) async {
      final h = _Harness(tester);
      await h.mount();
      await h.begin();
      final stale = tester.widget<TextButton>(_key('preview.pick')).onPressed!;
      await h.tap('preview.pick');
      h.host.ack(2);
      await tester.pumpAndSettle();
      await h.tap('preview.pick');
      h.host.binding(3);
      await tester.pumpAndSettle();
      stale();
      h.host.text(1, 'stale');
      await tester.pumpAndSettle();
      expect(h.host.messages, hasLength(5));
      h.host.text(4, 'new', (attachment: 73, request: 2));
      await tester.pumpAndSettle();
      h.host.binding(5);
      await tester.pumpAndSettle();
      expect(h.snapshot.text, 'new');
      await h.tool('关闭只读文本');
      h.checkOriginal();
      await h.finish();
    },
  );

  testWidgets(
    'tab ABA retires a pointer-down gesture and the saved callback before the next frame',
    (tester) async {
      final h = _Harness(tester);
      await h.mount();
      final first = h.owner.current!;
      await h.owner.open('b.txt');
      final second = h.owner.current!;
      h.owner.select(first);
      await tester.pumpAndSettle();
      final stale = tester.widget<TextButton>(_key('preview.pick')).onPressed!;
      final touch = await tester.startGesture(
        tester.getCenter(_key('preview.pick')),
      );
      h.owner.select(second);
      h.owner.select(first);
      stale();
      await tester.pump();
      await touch.up();
      await tester.pumpAndSettle();
      expect(h.host.messages, isEmpty);
      expect(first.text.value, _draft);
      expect(h.files.writes, 0);
      await h.finish();
    },
  );

  testWidgets(
    'identically named workspace replacement discards old reads, not the new controller',
    (tester) async {
      final h = _Harness(tester);
      await h.mount();
      await h.begin();
      final freshFiles = _Memory();
      final fresh = WorkspaceController(
        project: h.owner.project,
        files: freshFiles,
      );
      addTearDown(fresh.dispose);
      await fresh.open('a.txt');
      await h.show(fresh);
      h.host.ack(2);
      h.host.text(1);
      await tester.pumpAndSettle();
      expect(h.shell, same(fresh));
      expect(fresh.current!.text.text, 'demo baseline');
      expect(h.owner.current!.text.value, _draft);
      expect(freshFiles.writes + h.files.writes, 0);
      expect(h.host.messages, hasLength(3));
      await h.finish();
    },
  );

  testWidgets(
    'engine replacement during final check drops the old reply without probing the new port',
    (tester) async {
      final h = _Harness(tester);
      await h.mount();
      await h.begin();
      await h.delivered();
      final next = _FakeHost();
      await h.show(h.owner, replacement: next);
      h.host.binding(2);
      await tester.pumpAndSettle();
      expect(next.messages, isEmpty);
      h.checkOriginal();
      await h.finish();
    },
  );

  testWidgets(
    'a covering Flutter route cancels the pending request without dismissing that route',
    (tester) async {
      final h = _Harness(tester);
      await h.mount();
      await h.begin();
      final nav = Navigator.of(tester.element(_key('preview.pick')));
      unawaited(
        nav.push(
          MaterialPageRoute<void>(
            builder: (_) => const Scaffold(body: Text('other screen')),
          ),
        ),
      );
      await tester.pumpAndSettle();
      h.host.ack(2);
      h.host.text(1);
      await tester.pumpAndSettle();
      expect(find.text('other screen'), findsOneWidget);
      nav.pop();
      await tester.pumpAndSettle();
      h.checkOriginal();
      await h.finish();
    },
  );

  testWidgets(
    'detach retires only the owned viewer under a newer covering route',
    (tester) async {
      final h = _Harness(tester);
      await h.mount();
      await h.open();
      final nav = Navigator.of(tester.element(_key('preview.text')));
      unawaited(
        nav.push(
          MaterialPageRoute<void>(
            builder: (_) => const Scaffold(body: Text('keep this screen')),
          ),
        ),
      );
      await tester.pumpAndSettle();
      await h.detach();
      await h.state(AppLifecycleState.resumed);
      await tester.pumpAndSettle();
      expect(find.text('keep this screen'), findsOneWidget);
      expect(
        find.byKey(const ValueKey('preview.text'), skipOffstage: false),
        findsNothing,
      );
      nav.pop();
      await tester.pumpAndSettle();
      h.checkOriginal();
      expect(h.host.messages, hasLength(3));
      await h.finish();
    },
  );

  testWidgets(
    'invalid UTF-8 never starts a foreground recheck, even in a short split window',
    (tester) async {
      final h = _Harness(tester);
      await h.mount(size: const Size(480, 220));
      await h.begin();
      final bad = _reply(utf8.encode('x'));
      bad.setUint8(bad.lengthInBytes - 1, 255);
      h.host.messages[1].result.complete(bad);
      await tester.pumpAndSettle();
      expect(h.host.messages, hasLength(3));
      h.host.ack(2);
      await tester.pumpAndSettle();
      expect(find.text('所选文件不是有效的 UTF-8 文本。'), findsOneWidget);
      h.checkOriginal();
      await h.finish();
    },
  );

  testWidgets(
    'new UI retains directory and command retirement around preview action',
    (tester) async {
      final h = _Harness(tester);
      await h.mount();
      final refresh = tester
          .widget<IconButton>(
            find.byWidgetPredicate(
              (widget) => widget is IconButton && widget.tooltip == '刷新目录',
            ),
          )
          .onPressed!;
      final oldSave = tester.widget<IconButton>(_key('ide.save')).onPressed!;
      final first = h.owner.current!;
      await h.owner.refresh();
      final listed = h.files.lists;
      refresh();
      expect(h.files.lists, listed);
      await h.owner.open('b.txt');
      h.owner.select(first);
      oldSave();
      await tester.pumpAndSettle();
      expect(h.files.writes, 0);
      expect(first.text.value, _draft);
      expect(h.host.messages, isEmpty);
      await h.finish();
    },
  );

  testWidgets(
    'a newer observed binding retires the older epoch before even the next read',
    (tester) async {
      final h = _Harness(tester);
      await h.mount();
      await h.begin();
      await h.delivered();
      h.host.binding(2, 74);
      await tester.pumpAndSettle();
      expect(h.gate.status, PreviewTextAvailability.changing);
      expect(_complete(h.gate, h.gate.begin(h.host.port)!, epoch: 73), isFalse);
      expect(h.host.messages, hasLength(3));
      await h.approve(74);
      await h.tap('preview.pick');
      h.host.binding(3, 73);
      await tester.pumpAndSettle();
      expect(h.host.messages, hasLength(4));
      h.checkOriginal();
      expect(h.gate.status, PreviewTextAvailability.changing);
      await h.approve(74);
      await h.tap('preview.pick');
      h.host.binding(4, 74);
      await tester.pumpAndSettle();
      h.host.text(5, 'fresh', (attachment: 74, request: 1));
      await tester.pumpAndSettle();
      h.host.binding(6, 74);
      await tester.pumpAndSettle();
      expect(h.snapshot.text, 'fresh');
      await h.tool('关闭只读文本');
      h.checkOriginal();
      await h.finish();
    },
  );

  testWidgets(
    'late higher final binding from a cancelled visit cannot poison the current epoch',
    (tester) async {
      final h = _Harness(tester);
      await h.mount();
      await h.begin();
      await h.delivered();
      await h.tap('preview.pick');
      await h.tap('preview.pick');
      h.host.binding(2, 99);
      await tester.pumpAndSettle();
      h.host.binding(3, 73);
      await tester.pumpAndSettle();
      h.host.text(4, 'still current', (attachment: 73, request: 2));
      await tester.pumpAndSettle();
      h.host.binding(5);
      await tester.pumpAndSettle();
      expect(h.snapshot.text, 'still current');
      await h.tool('关闭只读文本');
      h.checkOriginal();
      await h.finish();
    },
  );

  testWidgets(
    'inactive owner blocks stale actions, then reactivation requires a new tap',
    (tester) async {
      final h = _Harness(tester);
      await h.mount();
      final stale = tester.widget<TextButton>(_key('preview.pick')).onPressed!;
      h.active.value = null;
      stale();
      await tester.pumpAndSettle();
      expect(tester.widget<TextButton>(_key('preview.pick')).onPressed, isNull);
      expect(h.host.messages, isEmpty);
      h.active.value = h.owner;
      stale();
      await tester.pumpAndSettle();
      expect(h.host.messages, isEmpty);
      expect(h.gate.status, PreviewTextAvailability.changing);
      await h.approve();
      await h.begin();
      h.host.messages[1].result.complete(_reply([], status: 1));
      await tester.pumpAndSettle();
      expect(h.host.messages, hasLength(2));
      expect(find.byType(SnackBar), findsNothing);
      h.checkOriginal();
      await h.finish();
    },
  );

  testWidgets(
    'same-frame owner ABA cancels once and retains serial on this port',
    (tester) async {
      final h = _Harness(tester);
      await h.mount();
      await h.begin();
      final other = WorkspaceController(project: 'demo', files: _Memory());
      addTearDown(other.dispose);
      h.active.value = other;
      h.active.value = h.owner;
      h.host.ack(2);
      h.host.text(1, 'expired');
      await tester.pumpAndSettle();
      h.checkOriginal();
      expect(h.gate.status, PreviewTextAvailability.changing);
      await h.approve();
      await h.tap('preview.pick');
      h.host.binding(3);
      await tester.pumpAndSettle();
      h.host.text(4, 'current', (attachment: 73, request: 2));
      await tester.pumpAndSettle();
      h.host.binding(5);
      await tester.pumpAndSettle();
      expect(h.snapshot.text, 'current');
      h.active.value = null;
      await tester.pumpAndSettle();
      h.checkOriginal();
      expect(h.host.messages, hasLength(6));
      await h.finish();
    },
  );

  testWidgets(
    'an empty workspace needs no fixture open and does not gain a tab',
    (tester) async {
      final h = _Harness(tester);
      await h.mount();
      final files = _Memory();
      final empty = WorkspaceController(project: 'empty', files: files);
      addTearDown(empty.dispose);
      await h.show(empty);
      await h.begin();
      h.host.text(1, '');
      await tester.pumpAndSettle();
      h.host.binding(2);
      await tester.pumpAndSettle();
      expect(h.snapshot.text, isEmpty);
      expect(h.field.readOnly, isTrue);
      await h.tool('关闭只读文本');
      expect(empty.tabs, isEmpty);
      expect(files.reads + files.writes, 0);
      expect(h.owner.current!.text.value, _draft);
      await h.finish();
    },
  );

  testWidgets(
    'bad initial binding, missing channel and exception details fail closed',
    (tester) async {
      final h = _Harness(tester);
      await h.mount();
      await h.tap('preview.pick');
      h.host.binding(0, 0);
      await tester.pumpAndSettle();
      expect(h.gate.status, PreviewTextAvailability.unavailable);
      await h.approve();
      await h.tap('preview.pick');
      h.host.messages[1].result.complete(null);
      await tester.pumpAndSettle();
      expect(h.gate.status, PreviewTextAvailability.unavailable);
      await h.approve();
      await h.tap('preview.pick');
      h.host.messages[2].result.completeError(
        StateError('synthetic-private-marker'),
      );
      await tester.pumpAndSettle();
      expect(h.host.messages, hasLength(3));
      expect(find.textContaining('synthetic-private-marker'), findsNothing);
      h.checkOriginal();
      await h.finish();
    },
  );

  testWidgets(
    'read deadline cancels the exact op; missing ACK never restores it',
    (tester) async {
      final h = _Harness(tester);
      await h.mount();
      await h.begin();
      await tester.pump(const Duration(seconds: 125));
      expect(h.host.messages, hasLength(3));
      expect(
        _codec.decodeMethodCall(h.host.messages[2].data).arguments,
        _ticket(_id),
      );
      await tester.pump(const Duration(seconds: 3));
      h.host.messages[2].result.complete(null);
      h.host.text(1, 'expired');
      await tester.pumpAndSettle();
      h.checkOriginal();
      expect(h.host.messages, hasLength(3));
      await h.finish();
    },
  );

  for (final status in <int, String>{
    2: '请选择一个可临时读取的文本文件。',
    3: '所选文件超过 4 MiB。',
    4: '所选文件不是有效的 UTF-8 文本。',
    5: '文件长度不一致，请重新选择。',
    6: '无法读取所选文件，请重试。',
  }.entries) {
    testWidgets(
      'host status ${status.key} has only its fixed message and cannot present',
      (tester) async {
        final h = _Harness(tester);
        await h.mount();
        await h.begin();
        h.host.messages[1].result.complete(_reply([], status: status.key));
        await tester.pumpAndSettle();
        expect(find.text(status.value), findsOneWidget);
        expect(h.host.messages, hasLength(2));
        h.checkOriginal();
        await h.finish();
      },
    );
  }

  for (final bad in <String, ByteData Function()>{
    'unknown status': () => _reply([], status: 7),
    'cancel with body': () => _reply([65], status: 1),
    'wrong attachment': () => _reply([65], id: (attachment: 74, request: 1)),
    'wrong serial': () => _reply([65], id: (attachment: 73, request: 2)),
    'user-visible NUL': () => _reply([65, 0, 66]),
    'truncated UTF-8': () => _reply([0xe4, 0xb8]),
    'noncanonical short length': () => ByteData.sublistView(
      Uint8List.fromList([0, 8, 254, 9, 0, ..._ticket(_id), 0, 65]),
    ),
    'trailing byte': () => ByteData.sublistView(
      Uint8List.fromList([
        ...Uint8List.sublistView(_reply([65])),
        0,
      ]),
    ),
    'one byte past 4 MiB': () =>
        _reply(Uint8List((4 << 20) + 1)..fillRange(0, (4 << 20) + 1, 65)),
  }.entries) {
    testWidgets('rejects ${bad.key} without publishing or retrying', (
      tester,
    ) async {
      final h = _Harness(tester);
      await h.mount();
      await h.begin();
      h.host.messages[1].result.complete(bad.value());
      await tester.pumpAndSettle();
      h.host.ack(2);
      await tester.pumpAndSettle();
      expect(h.host.messages, hasLength(3));
      h.checkOriginal();
      await h.finish();
    });
  }

  for (final count in [245, 246, 65527, 65528, 4 << 20]) {
    testWidgets(
      'canonical $count-byte body reaches binding check only, with no extra read',
      (tester) async {
        final h = _Harness(tester);
        await h.mount();
        await h.begin();
        h.host.messages[1].result.complete(
          _reply(Uint8List(count)..fillRange(0, count, 65)),
        );
        await tester.pumpAndSettle();
        expect(h.host.messages, hasLength(3));
        h.host.binding(2, 74);
        await tester.pumpAndSettle();
        h.checkOriginal();
        await h.finish();
      },
    );
  }

  testWidgets(
    'read-only accessible field exposes selection and no editing action',
    (tester) async {
      final h = _Harness(tester);
      await h.mount();
      expect(
        tester.getSemantics(_key('preview.pick')),
        isSemantics(isButton: true, hasTapAction: true, label: '只读打开单个文本文件'),
      );
      await h.open();
      final body = tester.getSemantics(_key('preview.text'));
      expect(
        body,
        isSemantics(
          isTextField: true,
          isReadOnly: true,
          hasSetSelectionAction: true,
          hasSetTextAction: false,
          hasPasteAction: false,
          hasCutAction: false,
        ),
      );
      await h.tool('关闭只读文本');
      h.checkOriginal();
      await h.finish();
    },
  );

  testWidgets(
    'only explicit copy writes to a fake clipboard; Cut and paste cannot edit',
    (tester) async {
      final h = _Harness(tester);
      await h.mount();
      final clipboard = <String>[];
      final port =
          TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
      port.setMockMethodCallHandler(SystemChannels.platform, (call) async {
        if (call.method == 'Clipboard.setData') {
          clipboard.add((call.arguments as Map)['text'] as String);
        }
        if (call.method == 'Clipboard.getData') return {'text': 'do not paste'};
        if (call.method == 'Clipboard.hasStrings') return {'value': true};
        return null;
      });
      addTearDown(
        () => port.setMockMethodCallHandler(SystemChannels.platform, null),
      );
      await h.open();
      expect(clipboard, isEmpty);
      h.snapshot.selection = const TextSelection(
        baseOffset: 4,
        extentOffset: 7,
      );
      await tester.pumpAndSettle();
      for (final key in [
        LogicalKeyboardKey.keyC,
        LogicalKeyboardKey.keyX,
        LogicalKeyboardKey.keyV,
      ]) {
        await tester.sendKeyDownEvent(LogicalKeyboardKey.controlLeft);
        await tester.sendKeyEvent(key);
        await tester.sendKeyUpEvent(LogicalKeyboardKey.controlLeft);
        await tester.pumpAndSettle();
      }
      expect(clipboard, ['two']);
      expect(h.snapshot.text, 'one two one');
      await h.tool('关闭只读文本');
      h.checkOriginal();
      await h.finish();
    },
  );

  testWidgets(
    'literal search by keyboard wraps and uses exact UTF-16 offsets in a short window',
    (tester) async {
      final h = _Harness(tester);
      await h.mount(size: const Size(420, 220));
      await h.begin();
      h.host.text(1, '🙂.*\r\n甲.*');
      await tester.pumpAndSettle();
      h.host.binding(2);
      await tester.pumpAndSettle();
      await tester.sendKeyDownEvent(LogicalKeyboardKey.controlLeft);
      await tester.sendKeyEvent(LogicalKeyboardKey.keyF);
      await tester.sendKeyUpEvent(LogicalKeyboardKey.controlLeft);
      await tester.pumpAndSettle();
      await tester.enterText(_key('preview.query'), '.*');
      await tester.pumpAndSettle();
      await h.tool('上一处');
      await tester.sendKeyEvent(LogicalKeyboardKey.escape);
      await tester.pumpAndSettle();
      expect(
        h.snapshot.selection,
        const TextSelection(baseOffset: 7, extentOffset: 9),
      );
      await h.tool('关闭只读文本');
      h.checkOriginal();
      await h.finish();
    },
  );

  testWidgets(
    'backwards search uses the same non-overlapping matches as forwards',
    (tester) async {
      final h = _Harness(tester);
      await h.mount();
      await h.begin();
      h.host.text(1, 'aaaaa');
      await tester.pumpAndSettle();
      h.host.binding(2);
      await tester.pumpAndSettle();
      await h.tool('查找（Ctrl+F / ⌘F）');
      await tester.enterText(_key('preview.query'), 'aa');
      await tester.pumpAndSettle();
      await h.tool('上一处');
      await h.tool('关闭查找');
      expect(
        h.snapshot.selection,
        const TextSelection(baseOffset: 2, extentOffset: 4),
      );
      await h.tool('关闭只读文本');
      h.checkOriginal();
      await h.finish();
    },
  );

  testWidgets(
    'retired search-close callback cannot pop the document or a later search',
    (tester) async {
      final h = _Harness(tester);
      await h.mount();
      await h.open();
      await h.tool('查找（Ctrl+F / ⌘F）');
      final close = tester
          .widget<IconButton>(
            find.byWidgetPredicate(
              (widget) => widget is IconButton && widget.tooltip == '关闭查找',
            ),
          )
          .onPressed!;
      await h.tool('关闭查找');
      close();
      await tester.pumpAndSettle();
      expect(_key('preview.text'), findsOneWidget);
      await h.tool('查找（Ctrl+F / ⌘F）');
      close();
      await tester.pumpAndSettle();
      expect(_key('preview.query'), findsOneWidget);
      await h.tool('关闭查找');
      await h.tool('关闭只读文本');
      h.checkOriginal();
      await h.finish();
    },
  );

  testWidgets(
    'narrow text action and cancel each expose a single named enabled button',
    (tester) async {
      final h = _Harness(tester);
      await h.mount(size: const Size(420, 360));
      expect(
        tester.getSemantics(_key('preview.pick')),
        isSemantics(isButton: true, hasTapAction: true, tooltip: '只读打开单个文本文件'),
      );
      await h.begin();
      expect(
        tester.getSemantics(_key('preview.pick')),
        isSemantics(isButton: true, hasTapAction: true, tooltip: '取消选择'),
      );
      await h.tap('preview.pick');
      h.host.ack(2);
      h.host.text(1, 'expired');
      await tester.pumpAndSettle();
      h.checkOriginal();
      await h.finish();
    },
  );

  testWidgets(
    'detaching an action while awaiting a read releases the lane and preserves serial',
    (tester) async {
      final h = _Harness(tester);
      await h.mount();
      await h.begin();
      await h.show(h.owner, enabled: false);
      h.host.ack(2);
      await h.show(h.owner);
      await h.tap('preview.pick');
      h.host.binding(3);
      await tester.pumpAndSettle();
      h.host.text(1, 'old');
      h.host.text(4, 'new', (attachment: 73, request: 2));
      await tester.pumpAndSettle();
      h.host.binding(5);
      await tester.pumpAndSettle();
      expect(h.snapshot.text, 'new');
      await h.tool('关闭只读文本');
      h.checkOriginal();
      await h.finish();
    },
  );

  testWidgets(
    'stale final binding is rejected after owner invalidation without a second read',
    (tester) async {
      final h = _Harness(tester);
      await h.mount();
      await h.begin();
      await h.delivered();
      h.active.value = null;
      h.host.binding(2);
      await tester.pumpAndSettle();
      expect(h.host.messages, hasLength(3));
      h.checkOriginal();
      await h.finish();
    },
  );

  testWidgets(
    'a nonzero frame offset is accepted; no provider buffer survives the handoff',
    (tester) async {
      final h = _Harness(tester);
      await h.mount();
      await h.begin();
      const text = '\uFEFF\uFEFFline\r\n甲🙂';
      final envelope = _reply(utf8.encode(text));
      final raw = Uint8List(envelope.lengthInBytes + 4)
        ..setAll(3, Uint8List.sublistView(envelope));
      h.host.messages[1].result.complete(
        ByteData.sublistView(raw, 3, raw.length - 1),
      );
      await tester.pumpAndSettle();
      raw.fillRange(0, raw.length, 0);
      h.host.binding(2);
      await tester.pumpAndSettle();
      expect(h.snapshot.text, text);
      await h.tool('关闭只读文本');
      h.checkOriginal();
      await h.finish();
    },
  );

  testWidgets(
    'composing searches cannot select an old query and search back keeps the document',
    (tester) async {
      final h = _Harness(tester);
      await h.mount();
      await h.open();
      await h.tool('查找（Ctrl+F / ⌘F）');
      final query = tester.widget<TextField>(_key('preview.query')).controller!;
      query.text = 'one';
      await tester.pumpAndSettle();
      query.value = const TextEditingValue(
        text: 'two',
        composing: TextRange(start: 0, end: 3),
      );
      await tester.pumpAndSettle();
      final next = tester.widget<IconButton>(
        find.byWidgetPredicate(
          (widget) => widget is IconButton && widget.tooltip == '下一处',
        ),
      );
      expect(next.onPressed, isNull);
      query.clearComposing();
      await tester.pumpAndSettle();
      await tester.binding.handlePopRoute();
      await tester.pumpAndSettle();
      expect(
        h.snapshot.selection,
        const TextSelection(baseOffset: 4, extentOffset: 7),
      );
      await tester.binding.handlePopRoute();
      await tester.pumpAndSettle();
      h.checkOriginal();
      await h.finish();
    },
  );

  testWidgets(
    'a held result is retired when its owner is cleared before resume',
    (tester) async {
      final h = _Harness(tester);
      await h.mount();
      await h.begin();
      await h.state(AppLifecycleState.inactive);
      h.host.text(1, 'expired');
      await tester.pump();
      h.active.value = null;
      h.active.value = h.owner;
      await h.state(AppLifecycleState.resumed);
      await tester.pumpAndSettle();
      expect(h.host.messages, hasLength(2));
      h.checkOriginal();
      await h.finish();
    },
  );

  testWidgets(
    'a valid body followed by a binding with trailing data never displays',
    (tester) async {
      final h = _Harness(tester);
      await h.mount();
      await h.begin();
      await h.delivered();
      final binding = _codec.encodeSuccessEnvelope(
        Uint8List.fromList([1, 0, 0, 0, 73]),
      );
      h.host.messages[2].result.complete(
        ByteData.sublistView(
          Uint8List.fromList([...Uint8List.sublistView(binding), 0]),
        ),
      );
      await tester.pumpAndSettle();
      expect(h.host.messages, hasLength(3));
      h.checkOriginal();
      await h.finish();
    },
  );

  testWidgets(
    'missing gate disables the existing constructor without a single message',
    (tester) async {
      final h = _Harness(tester);
      await h.mount(injectGate: false);
      expect(find.text('只读选择未启用'), findsOneWidget);
      expect(tester.widget<TextButton>(_key('preview.pick')).onPressed, isNull);
      await h.tap('preview.pick');
      await h.state(AppLifecycleState.inactive);
      await h.state(AppLifecycleState.resumed);
      expect(h.host.messages, isEmpty);
      h.checkOriginal();
      await h.finish();
    },
  );

  testWidgets(
    'disabled, checking, missing plugin and changing have distinct silent semantics',
    (tester) async {
      final h = _Harness(tester);
      await h.mount(verified: false, size: const Size(420, 360));
      Future<void> blocked(String label) async {
        await tester.pumpAndSettle();
        expect(find.byTooltip(label), findsOneWidget);
        expect(
          tester.widget<IconButton>(_key('preview.pick')).onPressed,
          isNull,
        );
        expect(
          tester.getSemantics(_key('preview.pick')),
          isSemantics(
            isButton: true,
            isEnabled: false,
            hasTapAction: false,
            tooltip: label,
          ),
        );
        await h.tap('preview.pick');
        expect(h.host.messages, isEmpty);
      }

      await blocked('只读选择未启用');
      final first = h.gate.begin(h.host.port)!;
      await blocked('正在核验只读宿主');
      expect(_complete(h.gate, first, plugin: false), isFalse);
      await blocked('只读选择插件未注册');
      expect(_complete(h.gate, first), isFalse);
      final second = h.gate.begin(h.host.port)!;
      await blocked('只读宿主已切换');
      h.gate.disable();
      expect(_complete(h.gate, second), isFalse);
      await blocked('只读选择未启用');
      h.checkOriginal();
      await h.finish();
    },
  );

  testWidgets(
    'every absent or negative host fact consumes its ticket without I/O',
    (tester) async {
      final h = _Harness(tester);
      await h.mount(verified: false);
      final gate = h.gate;
      Future<void> rejected(
        PreviewTextAvailability expected,
        bool Function(PreviewTextCheck) run,
      ) async {
        final ticket = gate.begin(h.host.port)!;
        expect(run(ticket), isFalse);
        expect(_complete(gate, ticket), isFalse);
        expect(gate.status, expected);
        await tester.pumpAndSettle();
        expect(
          tester.widget<TextButton>(_key('preview.pick')).onPressed,
          isNull,
        );
        expect(find.text(expected.label), findsOneWidget);
        expect(h.host.messages, isEmpty);
      }

      for (final value in <bool?>[null, false]) {
        await rejected(
          PreviewTextAvailability.unverified,
          (t) => _complete(gate, t, application: value),
        );
        await rejected(
          PreviewTextAvailability.unverified,
          (t) => _complete(gate, t, chooser: value),
        );
        await rejected(
          PreviewTextAvailability.unverified,
          (t) => _complete(gate, t, provider: value),
        );
        await rejected(
          PreviewTextAvailability.inactive,
          (t) => _complete(gate, t, activity: value),
        );
      }
      await rejected(
        PreviewTextAvailability.unverified,
        (t) => _complete(gate, t, plugin: null),
      );
      for (final epoch in <int?>[null, -1, 0, 0x100000000]) {
        await rejected(
          PreviewTextAvailability.inactive,
          (t) => _complete(gate, t, epoch: epoch),
        );
      }
      h.active.value = null;
      expect(gate.begin(h.host.port), isNull);
      expect(gate.status, PreviewTextAvailability.inactive);
      h.active.value = h.owner;
      await h.approve();
      expect(h.host.messages, isEmpty);
      h.checkOriginal();
      await h.finish();
    },
  );

  testWidgets(
    'late and foreign checks cannot poison a current host even before repaint',
    (tester) async {
      final h = _Harness(tester);
      await h.mount();
      final stale = tester.widget<TextButton>(_key('preview.pick')).onPressed!;
      final old = h.gate.begin(h.host.port)!;
      final other = PreviewTextGate(h.active);
      addTearDown(other.dispose);
      final current = h.gate.begin(h.host.port)!;
      expect(_complete(other, current), isFalse);
      expect(_complete(h.gate, old, epoch: 0xffffffff), isFalse);
      expect(_complete(h.gate, current), isTrue);
      expect(_complete(h.gate, current, plugin: false), isFalse);
      stale();
      await tester.pumpAndSettle();
      expect(h.gate.status, PreviewTextAvailability.ready);
      expect(h.host.messages, isEmpty);
      await h.begin();
      h.host.messages[1].result.complete(_reply([], status: 1));
      await tester.pumpAndSettle();
      h.checkOriginal();
      await h.finish();
    },
  );

  testWidgets(
    'an equal controller in a different owner signal is not the attested session',
    (tester) async {
      final h = _Harness(tester);
      await h.mount(verified: false);
      final scope = ValueNotifier<WorkspaceController?>(h.owner);
      final foreign = PreviewTextGate(scope);
      addTearDown(scope.dispose);
      addTearDown(foreign.dispose);
      expect(_complete(foreign, foreign.begin(h.host.port)!), isTrue);
      await h.show(h.owner, verified: false, other: foreign);
      expect(tester.widget<TextButton>(_key('preview.pick')).onPressed, isNull);
      await h.tap('preview.pick');
      expect(h.host.messages, isEmpty);
      h.checkOriginal();
      await h.finish();
    },
  );

  testWidgets('swapping a port back cannot restore the retired proof', (
    tester,
  ) async {
    final h = _Harness(tester);
    await h.mount();
    final other = _FakeHost();
    await h.show(h.owner, verified: false, replacement: other);
    expect(tester.widget<TextButton>(_key('preview.pick')).onPressed, isNull);
    await h.show(h.owner, verified: false);
    expect(tester.widget<TextButton>(_key('preview.pick')).onPressed, isNull);
    await h.approve();
    expect(
      tester.widget<TextButton>(_key('preview.pick')).onPressed,
      isNotNull,
    );
    expect(h.host.messages, isEmpty);
    expect(other.messages, isEmpty);
    await h.finish();
  });

  testWidgets(
    'a newer native binding cannot start a read under earlier approval',
    (tester) async {
      final h = _Harness(tester);
      await h.mount();
      await h.tap('preview.pick');
      h.host.binding(0, 74);
      await tester.pumpAndSettle();
      expect(h.host.messages, hasLength(1));
      expect(h.gate.status, PreviewTextAvailability.changing);
      expect(_complete(h.gate, h.gate.begin(h.host.port)!), isFalse);
      await h.approve(74);
      expect(h.host.messages, hasLength(1));
      await h.tap('preview.pick');
      h.host.binding(1, 74);
      await tester.pumpAndSettle();
      const fresh = (attachment: 74, request: 1);
      _requireRead(fresh, h.host.messages[2].data);
      h.host.messages[2].result.complete(_reply([], id: fresh, status: 1));
      await tester.pumpAndSettle();
      h.checkOriginal();
      await h.finish();
    },
  );

  testWidgets(
    'gate disabled before first binding wins without sending read or cancel',
    (tester) async {
      final h = _Harness(tester);
      await h.mount();
      await h.tap('preview.pick');
      h.gate.disable();
      h.host.binding(0);
      await tester.pumpAndSettle();
      expect(h.gate.status, PreviewTextAvailability.disabled);
      expect(h.host.messages, hasLength(1));
      h.checkOriginal();
      await h.finish();
    },
  );

  testWidgets(
    'replacing a live generation cancels only its old read and never probes the new port',
    (tester) async {
      final h = _Harness(tester);
      await h.mount();
      await h.begin();
      final other = _FakeHost();
      final pending = h.gate.begin(other.port)!;
      expect(h.host.messages, hasLength(3));
      expect(h.gate.status, PreviewTextAvailability.changing);
      h.host.ack(2);
      expect(_complete(h.gate, pending, epoch: 1), isTrue);
      h.host.messages[1].result.completeError(MissingPluginException('stale'));
      await h.show(h.owner, verified: false, replacement: other);
      expect(h.gate.status, PreviewTextAvailability.ready);
      expect(
        tester.widget<TextButton>(_key('preview.pick')).onPressed,
        isNotNull,
      );
      expect(h.host.messages, hasLength(3));
      expect(other.messages, isEmpty);
      h.checkOriginal();
      await h.finish();
    },
  );

  testWidgets(
    'late final binding cannot retire a newer host check for the same port',
    (tester) async {
      final h = _Harness(tester);
      await h.mount();
      await h.begin();
      await h.delivered();
      await h.approve(74);
      h.host.binding(2, 99);
      await tester.pumpAndSettle();
      expect(h.gate.status, PreviewTextAvailability.ready);
      expect(h.host.messages, hasLength(3));
      await h.tap('preview.pick');
      h.host.binding(3, 74);
      await tester.pumpAndSettle();
      h.host.text(4, 'fresh', (attachment: 74, request: 1));
      await tester.pumpAndSettle();
      h.host.binding(5, 74);
      await tester.pumpAndSettle();
      expect(h.snapshot.text, 'fresh');
      h.gate.disable();
      await tester.pumpAndSettle();
      h.checkOriginal();
      expect(h.host.messages, hasLength(6));
      await h.finish();
    },
  );

  testWidgets('native detach permanently retires its epoch on this messenger', (
    tester,
  ) async {
    final h = _Harness(tester);
    await h.mount();
    await h.detach();
    await h.state(AppLifecycleState.resumed);
    expect(h.gate.status, PreviewTextAvailability.changing);
    expect(_complete(h.gate, h.gate.begin(h.host.port)!), isFalse);
    expect(h.host.messages, isEmpty);
    await h.approve(74);
    expect(h.gate.status, PreviewTextAvailability.ready);
    h.checkOriginal();
    await h.finish();
  });

  testWidgets(
    'missing plugin is explicit; a null response alone means unavailable',
    (tester) async {
      final h = _Harness(tester);
      await h.mount();
      await h.tap('preview.pick');
      h.host.messages[0].result.completeError(
        MissingPluginException('private detail'),
      );
      await tester.pumpAndSettle();
      expect(h.gate.status, PreviewTextAvailability.missingPlugin);
      expect(find.textContaining('private detail'), findsNothing);
      await h.tap('preview.pick');
      expect(h.host.messages, hasLength(1));
      await h.approve();
      await h.tap('preview.pick');
      h.host.messages[1].result.complete(null);
      await tester.pumpAndSettle();
      expect(h.gate.status, PreviewTextAvailability.unavailable);
      expect(h.host.messages, hasLength(2));
      h.checkOriginal();
      await h.finish();
    },
  );

  testWidgets(
    'disposing the owner of a pending proof disables stale callbacks',
    (tester) async {
      final h = _Harness(tester);
      await h.mount();
      final stale = tester.widget<TextButton>(_key('preview.pick')).onPressed!;
      final check = h.gate.begin(h.host.port)!;
      h.gate.dispose();
      expect(h.gate.begin(h.host.port), isNull);
      expect(_complete(h.gate, check), isFalse);
      stale();
      await tester.pumpAndSettle();
      expect(tester.widget<TextButton>(_key('preview.pick')).onPressed, isNull);
      expect(h.host.messages, isEmpty);
      h.checkOriginal();
      await h.finish();
    },
  );

  for (final phase in ['disabled', 'checking']) {
    testWidgets(
      'native detach during $phase still retires the last approved epoch',
      (tester) async {
        final h = _Harness(tester);
        await h.mount();
        final pending = h.gate.begin(h.host.port)!;
        if (phase == 'disabled') h.gate.disable();
        await h.detach();
        await h.state(AppLifecycleState.resumed);
        expect(_complete(h.gate, pending), isFalse);
        expect(_complete(h.gate, h.gate.begin(h.host.port)!), isFalse);
        await tester.pumpAndSettle();
        expect(
          tester.widget<TextButton>(_key('preview.pick')).onPressed,
          isNull,
        );
        expect(h.host.messages, isEmpty);
        await h.approve(74);
        expect(h.gate.status, PreviewTextAvailability.ready);
        expect(h.host.messages, isEmpty);
        h.checkOriginal();
        await h.finish();
      },
    );
  }
}

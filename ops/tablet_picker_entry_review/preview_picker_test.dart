// The fixture bootstrap and native policy entrypoint are never called.
import 'dart:async';
import 'dart:convert';

import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:tianxuan_flutter_ui/tianxuan_flutter_ui.dart';
import 'package:tianxuan_rewrite/main.dart' show PreviewSurface;

import 'android_picker.dart';
import 'single_file.dart';

const _codec = StandardMethodCodec();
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

  void text(int n, [String value = 'one two one', PickId id = _id]) {
    PickWire.requireRequest(id, messages[n].data);
    messages[n].result.complete(
      PickWire.reply(id, PickStatus.text, utf8.encode(value)),
    );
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

final class _Harness {
  _Harness(this.tester);
  final WidgetTester tester;
  final host = _FakeHost();
  final files = _Memory();
  final totals = ValueNotifier((opens: 4, saves: 2));
  late final owner = WorkspaceController(project: 'demo', files: files);

  Future<void> mount({
    bool enabled = true,
    Size size = const Size(1024, 720),
  }) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = size;
    addTearDown(tester.view.resetPhysicalSize);
    addTearDown(tester.view.resetDevicePixelRatio);
    addTearDown(owner.dispose);
    addTearDown(totals.dispose);
    tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.resumed);
    await owner.open('a.txt');
    owner.current!.text.value = _draft;
    await show(owner, enabled: enabled);
    expect(host.messages, isEmpty);
  }

  Future<void> show(
    WorkspaceController controller, {
    bool enabled = true,
    _FakeHost? replacement,
  }) async {
    await tester.pumpWidget(
      PreviewSurface(
        controller: controller,
        totals: totals,
        nativeStatus: 'synthetic',
        selection: enabled
            ? (owner) => PreviewTextAction(
                owner: owner,
                port: (replacement ?? host).port,
              )
            : null,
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
    PickWire.requireRequest(_id, host.messages[1].data);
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
    expect(shell, isNot(same(owner)));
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

  WorkspaceController get shell =>
      tester.widget<IdeShell>(find.byType(IdeShell)).controller;

  void checkOriginal() {
    expect(shell, same(owner));
    expect(owner.current!.text.value, _draft);
    expect(owner.current!.dirty, isTrue);
    expect(files.reads, 1);
    expect(files.writes, 0);
    expect(totals.value, (opens: 4, saves: 2));
    expect(find.text('本次临时示例 · 打开 4 次 · 保存修改 2 次'), findsOneWidget);
  }

  Future<void> finish() async {
    await tester.pumpWidget(const SizedBox.shrink());
    await tester.pumpAndSettle();
    expect(host.port.pendingMessageCount, 0);
    expect(tester.takeException(), isNull);
  }
}

void main() {
  testWidgets('0.1.8 default surface remains fixture-only and sends nothing', (
    tester,
  ) async {
    final h = _Harness(tester);
    await h.mount(enabled: false);
    expect(_key('preview.pick'), findsNothing);
    expect(find.text('迁移预览 · 仅操作隔离示例 · synthetic'), findsOneWidget);
    h.checkOriginal();
    await h.finish();
  });

  testWidgets(
    'one gesture, one read, same binding; viewer cannot edit or save, search remains usable',
    (tester) async {
      final h = _Harness(tester);
      await h.mount();
      expect(find.text('只读打开单个文本文件'), findsOneWidget);
      expect(find.text('迁移预览 · 仅示例可保存 · synthetic'), findsOneWidget);
      await h.open();
      final viewer = h.shell;
      final buffer = viewer.current!;
      expect(buffer.readOnly, isTrue);
      expect(buffer.name, SingleFileSnapshot.name);
      expect(buffer.text.text, 'one two one');
      expect(tester.widget<TextField>(_key('ide.text')).readOnly, isTrue);
      expect(_key('ide.save'), findsNothing);
      expect(_key('ide.restore'), findsNothing);
      buffer.text.text = 'bad';
      expect(buffer.text.text, 'one two one');
      expect(await viewer.save(buffer), isFalse);
      await h.tap('ide.text');
      for (final modifier in [
        LogicalKeyboardKey.controlLeft,
        LogicalKeyboardKey.metaLeft,
      ]) {
        await tester.sendKeyDownEvent(modifier);
        await tester.sendKeyEvent(LogicalKeyboardKey.keyS);
        await tester.sendKeyUpEvent(modifier);
      }
      await h.tap('ide.inFile');
      await tester.enterText(_key('ide.inFile.query'), 'one');
      await tester.pumpAndSettle();
      await h.tap('ide.inFile.next');
      await h.tap('ide.inFile.close');
      expect(
        buffer.text.selection,
        const TextSelection(baseOffset: 8, extentOffset: 11),
      );
      await h.tap('ide.close');
      expect(viewer.disposed, isTrue);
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
      expect(h.shell.current!.text.text, '\uFEFF甲🙂\r\n');
      expect(h.shell.current!.readOnly, isTrue);
      await h.tap('ide.close');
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
      expect(find.text(SelectionFault.failed.label), findsOneWidget);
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
      expect(h.shell.current!.text.text, 'new');
      await h.tap('ide.close');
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
      final viewer = h.shell;
      final nav = Navigator.of(tester.element(_key('ide.text')));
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
      expect(viewer.disposed, isTrue);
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
      final bad = PickWire.reply(_id, PickStatus.text, utf8.encode('x'));
      bad.setUint8(bad.lengthInBytes - 1, 255);
      h.host.messages[1].result.complete(bad);
      await tester.pumpAndSettle();
      expect(h.host.messages, hasLength(3));
      h.host.ack(2);
      await tester.pumpAndSettle();
      expect(find.text(SelectionFault.nonText.label), findsOneWidget);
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
      await h.tap('preview.pick');
      h.host.binding(3, 73);
      await tester.pumpAndSettle();
      expect(h.host.messages, hasLength(4));
      h.checkOriginal();
      await h.tap('preview.pick');
      h.host.binding(4, 74);
      await tester.pumpAndSettle();
      h.host.text(5, 'fresh', (attachment: 74, request: 1));
      await tester.pumpAndSettle();
      h.host.binding(6, 74);
      await tester.pumpAndSettle();
      expect(h.shell.current!.text.text, 'fresh');
      await h.tap('ide.close');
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
      expect(h.shell.current!.text.text, 'still current');
      await h.tap('ide.close');
      h.checkOriginal();
      await h.finish();
    },
  );
}

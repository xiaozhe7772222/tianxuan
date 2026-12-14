import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:tianxuan_flutter_frontend/bridge/workspace_bridge.dart';
import 'package:tianxuan_flutter_frontend/workspace/workspace_desk.dart';

const _name = 'top.wkbin.tianxuan.front/workspace';
const _events = MethodChannel('$_name-events');
const _methods = MethodChannel(_name);
const _session = '11111111-1111-4111-a111-111111111111';
const _project = '22222222-2222-4222-a222-222222222222';
const _preview = '33333333-3333-4333-a333-333333333333';
const _new = '44444444-4444-4444-a444-444444444444';

Map<String, Object?> _frame(
  int revision, {
  bool empty = false,
  bool selected = false,
  String? previewId,
  String? error,
  String text = '原文',
}) => {
  'v': 1,
  'session': _session,
  'revision': revision,
  'projects': [
    if (!empty)
      {'id': _project, 'name': '原项目', 'type': 'GENERAL', 'shared': false},
  ],
  'selectedId': selected || previewId != null ? _project : null,
  'folders': <String>[],
  'entries': <Object>[],
  'page': 0,
  'hasNext': false,
  'preview': previewId == null
      ? null
      : {'id': previewId, 'name': '笔记.txt', 'text': text},
  'error': error,
};

class _Wire {
  final messenger =
      TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
  final subscriptions = <String>[];
  final calls = <MethodCall>[];
  final controller = WorkspaceController();
  int opens = 0;
  Future<Object?> Function(MethodCall)? respond;

  Future<void> mount(WidgetTester tester, {double height = 500}) async {
    messenger.setMockMethodCallHandler(_events, (call) async {
      subscriptions.add(call.method);
      if (call.method == 'listen') expect(call.arguments, const {'v': 1});
      return null;
    });
    messenger.setMockMethodCallHandler(_methods, (call) async {
      calls.add(call);
      if (respond == null) throw StateError('Unexpected platform action');
      return respond!(call);
    });
    controller
      ..start()
      ..start();
    await showDesk(tester, height: height);
  }

  Future<void> showDesk(WidgetTester tester, {double height = 500}) =>
      tester.pumpWidget(
        MaterialApp(
          home: Scaffold(
            body: SizedBox(
              width: 272,
              height: height,
              child: WorkspaceDesk(
                controller: controller,
                onNativeWorkspace: () => opens++,
              ),
            ),
          ),
        ),
      );

  Future<void> send(WidgetTester tester, Object frame) async {
    await messenger.handlePlatformMessage(
      _events.name,
      const StandardMethodCodec().encodeSuccessEnvelope(frame),
      (_) {},
    );
    await tester.pump();
  }

  Future<void> close(WidgetTester tester) async {
    await tester.pumpWidget(const SizedBox.shrink());
    controller.dispose();
    await tester.pump();
    messenger.setMockMethodCallHandler(_events, null);
    messenger.setMockMethodCallHandler(_methods, null);
  }
}

void main() {
  testWidgets(
    'empty workspace opens original workbench and listens only once',
    (tester) async {
      final wire = _Wire();
      await wire.mount(tester);
      await wire.send(tester, _frame(1, empty: true));
      expect(find.text('还没有项目'), findsOneWidget);
      await tester.tap(find.text('打开原工作台'));
      await tester.pump();
      expect(wire.opens, 1);
      expect(wire.calls, isEmpty);
      await wire.send(tester, _frame(2));
      expect(find.text('原项目'), findsOneWidget);
      expect(wire.subscriptions, ['listen']);
      await wire.close(tester);
      expect(wire.subscriptions, ['listen', 'cancel']);
    },
  );

  testWidgets(
    'conflict preserves editor draft across pane removal and back dialog',
    (tester) async {
      final wire = _Wire();
      await wire.mount(tester);
      await wire.send(tester, _frame(1, previewId: _preview));
      await tester.enterText(find.byType(TextField), '我的草稿');
      await tester.pump();
      wire.respond = (call) async =>
          _frame(2, previewId: _preview, error: 'CONFLICT');
      await tester.tap(find.byTooltip('保存到原文件'));
      await tester.pumpAndSettle();
      expect(wire.calls.single.method, 'save');
      expect(wire.calls.single.arguments, {
        'v': 1,
        'session': _session,
        'revision': 1,
        'previewId': _preview,
        'text': '我的草稿',
      });
      expect(find.textContaining('文件已在别处修改'), findsOneWidget);
      expect(wire.controller.draftText, '我的草稿');
      await tester.pumpWidget(const SizedBox.shrink());
      await wire.showDesk(tester);
      expect(
        tester.widget<TextField>(find.byType(TextField)).controller!.text,
        '我的草稿',
      );
      await tester.tap(find.byTooltip('返回上一级'));
      await tester.pumpAndSettle();
      await tester.tap(find.text('保留'));
      await tester.pumpAndSettle();
      expect(wire.calls, hasLength(1));
      expect(wire.controller.dirty, isTrue);
      wire.respond = (call) async => _frame(3, selected: true);
      await tester.tap(find.byTooltip('返回上一级'));
      await tester.pumpAndSettle();
      await tester.tap(find.text('丢弃'));
      await tester.pumpAndSettle();
      expect(wire.calls.last.method, 'back');
      expect(wire.controller.recoveredText, isNull);
      expect(wire.controller.dirty, isFalse);
      await wire.close(tester);
    },
  );

  testWidgets(
    'rebound project detaches the draft instead of silently retargeting',
    (tester) async {
      final wire = _Wire();
      await wire.mount(tester);
      await wire.send(tester, _frame(1, previewId: _preview));
      await tester.enterText(find.byType(TextField), '仍需取回');
      await tester.pump();
      await wire.send(tester, _frame(2, error: 'CHANGED'));
      expect(wire.controller.recoveredText, '仍需取回');
      expect(find.text('丢弃草稿'), findsOneWidget);
      expect(find.byType(TextField), findsNothing);
      expect(await wire.controller.save(_preview, 'still old'), isFalse);
      expect(await wire.controller.select(_project), isFalse);
      expect(wire.calls, isEmpty);
      await tester.tap(find.text('丢弃草稿'));
      await tester.pumpAndSettle();
      await tester.tap(find.text('丢弃'));
      await tester.pumpAndSettle();
      expect(find.text('原项目'), findsOneWidget);
      await wire.close(tester);
    },
  );

  testWidgets('late reply cannot overwrite a newer registry event', (
    tester,
  ) async {
    final wire = _Wire();
    await wire.mount(tester);
    await wire.send(tester, _frame(1));
    final pending = Completer<Object?>();
    wire.respond = (_) => pending.future;
    final result = wire.controller.select(_project);
    await tester.pump();
    expect(await wire.controller.select(_project), isFalse);
    await wire.send(tester, _frame(3, empty: true, error: 'CHANGED'));
    pending.complete(_frame(2, selected: true));
    await tester.pump();
    await result;
    expect(wire.controller.state.project, isNull);
    expect(wire.controller.state.projects, isEmpty);
    expect(wire.controller.state.revision, 3);
    expect(wire.controller.state.busy, isFalse);
    await wire.send(tester, _frame(2, selected: true));
    expect(wire.controller.state.project, isNull);
    await wire.close(tester);
  });

  testWidgets('empty text is a valid edit and receives a fresh save handle', (
    tester,
  ) async {
    final wire = _Wire();
    await wire.mount(tester);
    await wire.send(tester, _frame(1, previewId: _preview));
    wire.respond = (_) async => _frame(2, previewId: _new, text: '');
    await tester.enterText(find.byType(TextField), '');
    await tester.pump();
    await tester.tap(find.byTooltip('保存到原文件'));
    await tester.pumpAndSettle();
    expect(wire.controller.state.preview!.id, _new);
    expect(wire.controller.state.preview!.text, '');
    expect(wire.controller.dirty, isFalse);
    expect(wire.controller.recoveredText, isNull);
    expect(await wire.controller.save(_preview, '不能重放'), isFalse);
    expect(wire.calls, hasLength(1));
    await wire.close(tester);
  });

  testWidgets(
    'interrupted save retains draft without forwarding host error details',
    (tester) async {
      final wire = _Wire();
      await wire.mount(tester, height: 140);
      await wire.send(tester, _frame(1, previewId: _preview));
      wire.respond = (_) async => throw PlatformException(
        code: 'inactive',
        message: '/private/internal/not-for-display',
      );
      final result = wire.controller.save(_preview, '草稿');
      await tester.pump();
      expect(await result, isFalse);
      expect(wire.controller.draftText, '草稿');
      expect(wire.controller.state.errorCode, 'INTERRUPTED');
      expect(wire.controller.state.error!.contains('/private'), isFalse);
      expect(tester.takeException(), isNull);
      await wire.close(tester);
    },
  );

  testWidgets('malformed event clears stale content and refresh resubscribes', (
    tester,
  ) async {
    final wire = _Wire();
    await wire.mount(tester);
    await wire.send(tester, _frame(1, previewId: _preview));
    await wire.send(tester, {..._frame(2), 'v': 2});
    expect(wire.controller.state.preview, isNull);
    expect(wire.controller.state.errorCode, 'UNAVAILABLE');
    final reconnect = wire.controller.refresh();
    await tester.pump();
    await reconnect;
    await wire.send(tester, {..._frame(1, empty: true), 'session': _new});
    expect(wire.controller.state.session, _new);
    expect(wire.subscriptions, ['listen', 'cancel', 'listen']);
    await wire.close(tester);
  });

  testWidgets('disposed owner ignores an in-flight method reply', (
    tester,
  ) async {
    final wire = _Wire();
    await wire.mount(tester);
    await wire.send(tester, _frame(1));
    final pending = Completer<Object?>();
    wire.respond = (_) => pending.future;
    final result = wire.controller.select(_project);
    await tester.pump();
    await wire.close(tester);
    pending.complete(_frame(2, selected: true));
    await tester.pump();
    expect(await result, isFalse);
    expect(wire.controller.state.project, isNull);
    expect(tester.takeException(), isNull);
  });
}

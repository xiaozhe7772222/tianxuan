import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:tianxuan_flutter_frontend/agent/agent_desk.dart';
import 'package:tianxuan_flutter_frontend/bridge/chat_bridge.dart';

/// The fake exists exclusively at the transport boundary. The widgets and
/// controller are the same objects mounted in the Android workbench shell.
class _Port implements ChatPort {
  final stream = StreamController<Object?>.broadcast(sync: true);
  final calls = <(String, DeskMap)>[];
  Completer<Object?>? pending;
  bool offline = false;
  @override
  Stream<Object?> events() => stream.stream;
  @override
  Future<Object?> invoke(String method, DeskMap args) async {
    calls.add((method, args));
    if (offline) throw StateError('raw-host-exception');
    if (method == 'probe') return {'v': 1, 'kind': 'ready'};
    if (method == 'searchLocal') return pending?.future ?? _matches;
    return {'v': 1, 'kind': 'accepted'};
  }
}

DeskMap _sessions([
  String selected = 'a',
  String title = '项目记录',
  int updated = 1,
]) => {
  'v': 1,
  'kind': 'sessions',
  'selected': selected,
  'total': 2,
  'items': [
    {
      'id': 'a',
      'title': title,
      'state': 'WAITING_APPROVAL',
      'updated': updated,
    },
    {'id': 'b', 'title': '第二会话', 'state': 'RUNNING', 'updated': 3},
  ],
};

DeskMap _transcript([String owner = 'a', String text = '可见回复']) => {
  'v': 1,
  'kind': 'transcript',
  'owner': owner,
  'limited': false,
  'items': [
    {'role': 'user', 'text': '请查找摘要', 'citations': []},
    {
      'role': 'assistant',
      'text': text,
      'reasoning': 'not-visible',
      'citations': [
        {'title': '资料.md', 'index': 0, 'excerpt': '本地引用'},
      ],
    },
  ],
};

const _books = {
  'v': 1,
  'kind': 'documents',
  'total': 2,
  'revision': 12,
  'items': [
    {'id': 'one', 'title': '同名文档', 'chunks': 2},
    {'id': 'two', 'title': '同名文档', 'chunks': 3},
  ],
};
const _matches = {
  'v': 1,
  'kind': 'matches',
  'revision': 12,
  'items': [
    {'title': '同名文档', 'index': 2, 'excerpt': '本地检索结果'},
  ],
};
const _workflows = {
  'v': 1,
  'kind': 'workflows',
  'total': 2,
  'selected': 'w1',
  'items': [
    {
      'id': 'w1',
      'title': '校对',
      'active': 1,
      'pending': 1,
      'count': 2,
      'builtin': false,
    },
    {
      'id': 'w2',
      'title': '另一个工作流',
      'active': 0,
      'pending': 0,
      'count': 0,
      'builtin': true,
    },
  ],
  'graph': {
    'nodes': [
      {
        'title': '收集材料',
        'x': 15,
        'y': 20,
        'state': 'SUCCESS',
        'type': 'TRIGGER',
      },
      {
        'title': '检查材料',
        'x': 330,
        'y': 20,
        'state': 'WAITING_APPROVAL',
        'type': 'HUMAN_APPROVAL',
      },
    ],
    'edges': [
      [0, 1],
    ],
  },
};

Future<ChatController> _controller(_Port port) async {
  final controller = ChatController(port: port);
  addTearDown(() async {
    controller.dispose();
    await port.stream.close();
  });
  await controller.start();
  if (!port.offline) {
    port.stream
      ..add(_sessions())
      ..add(_transcript())
      ..add(_books)
      ..add(_workflows);
  }
  return controller;
}

Future<void> _mount(
  WidgetTester tester,
  Widget child, {
  double width = 360,
  double height = 560,
  double scale = 1,
  bool dark = false,
}) async {
  await tester.pumpWidget(
    MaterialApp(
      theme: ThemeData(brightness: dark ? Brightness.dark : Brightness.light),
      home: Scaffold(
        body: Center(
          child: MediaQuery(
            data: MediaQueryData(
              textScaler: TextScaler.linear(scale),
              size: Size(width, height),
            ),
            child: SizedBox(width: width, height: height, child: child),
          ),
        ),
      ),
    ),
  );
  await tester.pump();
}

void main() {
  test('host selection alone changes the transcript; delayed and stale commands are ignored', () async {
    final port = _Port();
    final chat = await _controller(port);
    final old = chat.sessions!.selected!;
    await chat.start();
    expect(port.calls.length, 1);
    expect(await chat.watchSession('forged'), isFalse);
    expect(await chat.watchSession('b'), isTrue);
    expect(chat.sessions!.selected!.id, 'a');
    port.stream.add(_sessions('b'));
    expect(chat.transcript, isNull);
    port.stream.add(_transcript('a', 'late-a'));
    expect(chat.transcript, isNull);
    port.stream.add(_transcript('b', 'fresh-b'));
    expect(chat.transcript!.lines.last.text, 'fresh-b');
    expect(await chat.renameSession(old, '勿改'), isFalse);
    expect(port.calls.map((e) => e.$1), ['probe', 'watchSession']);
    port.stream.add({'v': 1, 'kind': 'reset'});
    expect(chat.transcript, isNull);
    expect(chat.library, isNull);
    expect(chat.workflows, isNull);
  });

  test('edits must match current timestamp; no optimistic title', () async {
    final port = _Port();
    final chat = await _controller(port);
    final row = chat.sessions!.selected!;
    expect(await chat.renameSession(row, ' '), isFalse);
    expect(await chat.renameSession(row, '新标题'), isTrue);
    expect(chat.sessions!.selected!.title, '项目记录');
    port.stream.add(_sessions('a', '已保存', 22));
    expect(await chat.renameSession(row, '再改'), isFalse);
    expect(chat.sessions!.selected!.title, '已保存');
  });

  test('local query rejects forged selectors and late results after library changes', () async {
    final port = _Port()..pending = Completer<Object?>();
    final chat = await _controller(port);
    expect(await chat.searchLocal('@kb:#one 信任'), isNull);
    expect(await chat.searchLocal('问题', documentId: 'wrong'), isNull);
    expect(port.calls.length, 1);
    final future = chat.searchLocal('问题', documentId: 'two');
    port.stream.add({..._books, 'revision': 13});
    port.pending!.complete(_matches);
    expect(await future, isNull);
  });

  test('malformed edges and unknown versions fail closed', () async {
    final port = _Port();
    final chat = await _controller(port);
    port.stream.add({
      ..._workflows,
      'graph': {
        'nodes': [],
        'edges': [
          [0, 10],
        ],
      },
    });
    expect(chat.failed(DeskPane.workflows), isTrue);
    expect(chat.transcript, isNull);
    await chat.retry();
    port.stream.add({..._sessions(), 'v': 99});
    expect(chat.sessions, isNull);
    expect(chat.failed(DeskPane.sessions), isTrue);
  });

  testWidgets(
    'unbound host reports an unavailable state instead of fabricated data',
    (tester) async {
      final port = _Port()..offline = true;
      final chat = await _controller(port);
      await _mount(tester, AgentDesk(controller: chat));
      expect(find.text('会话列表暂不可用'), findsOneWidget);
      expect(find.textContaining('raw-host'), findsNothing);
      port.offline = false;
      await tester.tap(find.text('重新连接'));
      await tester.pump();
      port.stream.add({
        'v': 1,
        'kind': 'sessions',
        'items': [],
        'total': 0,
        'selected': null,
      });
      await tester.pump();
      expect(find.text('暂无会话'), findsOneWidget);
    },
  );

  testWidgets(
    'phone: transcript, citation, explicit native entry, selection and rename',
    (tester) async {
      final port = _Port();
      final chat = await _controller(port);
      var opened = 0;
      await _mount(
        tester,
        AgentDesk(controller: chat, onOpenNative: () => opened++),
      );
      expect(find.text('可见回复'), findsOneWidget);
      expect(find.textContaining('not-visible'), findsNothing);
      expect(find.text('等待审批或回答'), findsOneWidget);
      await tester.tap(find.text('引用片段 (1)'));
      await tester.pumpAndSettle();
      expect(find.text('本地引用'), findsOneWidget);
      await tester.tap(find.text('发送／审批请打开原工作台'));
      await tester.pump();
      expect(opened, 1);
      await tester.tap(find.byTooltip('选择会话'));
      await tester.pumpAndSettle();
      await tester.tap(find.text('第二会话'));
      await tester.pumpAndSettle();
      expect(port.calls.last.$1, 'watchSession');
      expect(port.calls.last.$2, {'v': 1, 'id': 'b'});
      port.stream
        ..add(_sessions('b'))
        ..add(_transcript('b', '新正文'));
      await tester.pump();
      expect(find.text('可见回复'), findsNothing);
      await tester.tap(find.byTooltip('重命名会话'));
      await tester.pumpAndSettle();
      final field = find.descendant(
        of: find.byType(AlertDialog),
        matching: find.byType(TextField),
      );
      await tester.enterText(field, '编辑标题');
      await tester.pump();
      await tester.tap(find.text('保存'));
      await tester.pumpAndSettle();
      expect(port.calls.last.$1, 'renameSession');
      expect(port.calls.last.$2, {
        'v': 1,
        'id': 'b',
        'title': '编辑标题',
        'updated': 3,
      });
      expect(find.text('第二会话'), findsOneWidget);
    },
  );

  testWidgets(
    'knowledge tab scopes equal names by stable ID and shows one-based excerpts',
    (tester) async {
      final port = _Port();
      final chat = await _controller(port);
      await _mount(tester, AgentDesk(controller: chat));
      await tester.tap(find.text('知识库'));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const ValueKey('book:two')));
      await tester.pump();
      await tester.enterText(find.byKey(const Key('kb-query')), '关键词');
      await tester.pump();
      await tester.tap(find.byTooltip('本地检索'));
      await tester.pumpAndSettle();
      expect(port.calls.last.$1, 'searchLocal');
      expect(port.calls.last.$2, {
        'v': 1,
        'id': 'two',
        'query': '关键词',
        'revision': 12,
      });
      expect(find.text('片段 3'), findsOneWidget);
      expect(find.text('本地检索结果'), findsOneWidget);
      await tester.tap(find.byTooltip('取消文档限定'));
      await tester.pump();
      expect(find.text('本地检索结果'), findsNothing);
    },
  );

  testWidgets('typing again invalidates the currently pending local search', (
    tester,
  ) async {
    final port = _Port()..pending = Completer<Object?>();
    final chat = await _controller(port);
    await _mount(tester, KnowledgeDesk(controller: chat));
    final field = find.byKey(const Key('kb-query'));
    await tester.enterText(field, '旧查询');
    await tester.pump();
    await tester.tap(find.byTooltip('本地检索'));
    await tester.pump();
    await tester.enterText(field, '不同查询');
    port.pending!.complete(_matches);
    await tester.pumpAndSettle();
    expect(find.text('本地检索结果'), findsNothing);
  });

  testWidgets(
    'workflow canvas, node inspector and list never issue a run or approval',
    (tester) async {
      final port = _Port();
      final chat = await _controller(port);
      await _mount(tester, WorkflowDesk(controller: chat));
      final viewer = find.byKey(const Key('workflow-canvas'));
      expect(viewer, findsOneWidget);
      await tester.drag(viewer, const Offset(-48, 13));
      await tester.pumpAndSettle();
      await tester.tap(find.byTooltip('适应全图'));
      await tester.pump();
      await tester.tap(find.text('收集材料'));
      await tester.pumpAndSettle();
      expect(find.text('后续节点'), findsOneWidget);
      expect(find.text('• 检查材料'), findsOneWidget);
      await tester.tap(find.text('关闭'));
      await tester.pumpAndSettle();
      await tester.tap(find.byTooltip('显示节点列表'));
      await tester.pumpAndSettle();
      expect(find.text('人工审批 · 待审批'), findsOneWidget);
      expect(port.calls.map((c) => c.$1), ['probe']);
    },
  );

  testWidgets(
    'narrow pin and wide dock retain all surfaces at large text scale',
    (tester) async {
      final port = _Port();
      final chat = await _controller(port);
      for (final width in [272.0, 780.0]) {
        for (final child in [
          AgentDesk(controller: chat),
          KnowledgeDesk(controller: chat),
          WorkflowDesk(controller: chat),
        ]) {
          await _mount(
            tester,
            child,
            width: width,
            height: 340,
            scale: 1.5,
            dark: true,
          );
          expect(tester.takeException(), isNull);
        }
      }
      await tester.tap(find.text('另一个工作流'));
      await tester.pump();
      expect(port.calls.last.$1, 'watchWorkflow');
      expect(port.calls.last.$2, {'v': 1, 'id': 'w2'});
    },
  );
}

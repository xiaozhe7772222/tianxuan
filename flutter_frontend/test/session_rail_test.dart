import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:tianxuan_flutter_frontend/agent/agent_desk.dart';
import 'package:tianxuan_flutter_frontend/bridge/chat_bridge.dart';

class _RailHost implements ChatPort {
  final feed = StreamController<Object?>.broadcast(sync: true);
  final calls = <(String, DeskMap)>[];
  int subscriptions = 0;

  @override
  Stream<Object?> events() {
    subscriptions++;
    return feed.stream;
  }

  @override
  Future<Object?> invoke(String method, DeskMap args) async {
    calls.add((method, args));
    return {'v': 1, 'kind': method == 'probe' ? 'ready' : 'accepted'};
  }

  void select(String id) {
    feed
      ..add({
        'v': 1,
        'kind': 'sessions',
        'selected': id,
        'total': 2,
        'items': [
          {'id': 'a', 'title': '首个会话', 'state': 'IDLE', 'updated': 1},
          {'id': 'b', 'title': '另一会话', 'state': 'COMPLETED', 'updated': 2},
        ],
      })
      ..add({
        'v': 1,
        'kind': 'transcript',
        'owner': id,
        'limited': false,
        'items': [
          {
            'role': 'assistant',
            'text': id == 'a' ? '首个正文' : '另一正文',
            'citations': [],
          },
        ],
      });
  }
}

Future<ChatController> _open(
  WidgetTester t,
  _RailHost host,
  double width,
) async {
  t.view.devicePixelRatio = 1;
  t.view.physicalSize = Size(width, 800);
  addTearDown(t.view.resetDevicePixelRatio);
  addTearDown(t.view.resetPhysicalSize);
  final controller = ChatController(port: host);
  addTearDown(() async {
    controller.dispose();
    await host.feed.close();
  });
  await controller.start();
  host.select('a');
  host.feed.add({
    'v': 1,
    'kind': 'documents',
    'revision': 1,
    'items': [],
    'total': 0,
  });
  return controller;
}

Widget _shell(ChatController chat, {VoidCallback? showRail}) => MaterialApp(
  home: Scaffold(
    body: Row(
      children: [
        if (showRail != null)
          SizedBox(
            width: 272,
            child: SessionRail(controller: chat, onSelect: showRail),
          ),
        Expanded(
          child: AgentDesk(
            controller: chat,
            externalSessions: showRail != null,
          ),
        ),
      ],
    ),
  ),
);

void main() {
  testWidgets('the existing phone picker remains host-authoritative', (
    t,
  ) async {
    final host = _RailHost();
    final chat = await _open(t, host, 360);
    await t.pumpWidget(_shell(chat));
    await t.pump();
    expect(find.byType(SessionRail), findsNothing);
    await t.tap(find.byTooltip('选择会话'));
    await t.pumpAndSettle();
    await t.tap(find.text('另一会话'));
    await t.pumpAndSettle();
    expect(host.calls.map((e) => e.$1), ['probe', 'watchSession']);
    expect(host.calls.last.$2, {'v': 1, 'id': 'b'});
    expect(find.text('首个正文'), findsOneWidget);
    host.select('b');
    await t.pump();
    expect(find.text('另一正文'), findsOneWidget);
    expect(host.subscriptions, 1);
  });

  testWidgets(
    'wide rail filters locally and shares exactly one host stream with chat',
    (t) async {
      final host = _RailHost();
      final chat = await _open(t, host, 1360);
      var opened = 0;
      await t.pumpWidget(_shell(chat, showRail: () => opened++));
      await t.pump();
      final rail = find.byType(SessionRail);
      expect(find.text('另一会话'), findsOneWidget);
      expect(find.byTooltip('选择会话'), findsNothing);
      expect(host.calls.map((e) => e.$1), ['probe']);
      expect(opened, 0);
      await t.tap(find.descendant(of: rail, matching: find.text('首个会话')));
      await t.pump();
      expect(opened, 1);
      final filter = find.descendant(
        of: rail,
        matching: find.byType(TextField),
      );
      await t.enterText(filter, '另一');
      await t.pump();
      expect(
        find.descendant(of: rail, matching: find.text('首个会话')),
        findsNothing,
      );
      expect(host.calls.map((e) => e.$1), ['probe']);
      await t.tap(find.text('另一会话'));
      await t.pump();
      expect(opened, 2);
      expect(host.calls.map((e) => e.$1), ['probe', 'watchSession']);
      expect(host.calls.last.$2, {'v': 1, 'id': 'b'});
      expect(find.text('首个正文'), findsOneWidget);
      host.select('b');
      await t.pump();
      expect(find.text('另一正文'), findsOneWidget);
      expect(host.subscriptions, 1);
      expect(t.takeException(), isNull);
    },
  );

  testWidgets(
    'closing or resizing the rail restores each layout without navigation',
    (t) async {
      final host = _RailHost();
      final chat = await _open(t, host, 1360);
      await t.pumpWidget(_shell(chat));
      await t.pump();
      expect(find.byType(SessionRail), findsNothing);
      expect(find.text('另一会话'), findsOneWidget);
      await t.pumpWidget(
        _shell(chat, showRail: () => fail('mount must not navigate')),
      );
      await t.pump();
      expect(find.text('另一会话'), findsOneWidget);
      t.view.physicalSize = const Size(640, 800);
      await t.pump();
      expect(find.byTooltip('选择会话'), findsNothing);
      expect(find.text('另一会话'), findsOneWidget);
      await t.pumpWidget(_shell(chat));
      await t.pump();
      expect(find.byTooltip('选择会话'), findsOneWidget);
      expect(find.text('另一会话'), findsNothing);
      expect(find.text('首个正文'), findsOneWidget);
      expect(host.subscriptions, 1);
      expect(host.calls.map((e) => e.$1), ['probe']);
      expect(t.takeException(), isNull);
    },
  );

  testWidgets('moving the catalog out does not remount a scrolled transcript', (
    t,
  ) async {
    final host = _RailHost();
    final chat = await _open(t, host, 1360);
    host.feed.add({
      'v': 1,
      'kind': 'transcript',
      'owner': 'a',
      'limited': false,
      'items': [
        for (var i = 0; i < 32; i++)
          {'role': 'user', 'text': '正文 ' + i.toString(), 'citations': []},
      ],
    });
    await t.pumpWidget(_shell(chat));
    await t.pump();
    final list = find.ancestor(
      of: find.text('正文 31'),
      matching: find.byType(ListView),
    );
    final scroller = find
        .descendant(of: list, matching: find.byType(Scrollable))
        .first;
    final state = t.state<ScrollableState>(scroller);
    state.position.jumpTo(220);
    await t.pump();
    await t.pumpWidget(
      _shell(chat, showRail: () => fail('mount must not navigate')),
    );
    await t.pump();
    expect(state.mounted, isTrue);
    expect(state.position.pixels, closeTo(220, .1));
    await t.pumpWidget(_shell(chat));
    await t.pump();
    expect(state.mounted, isTrue);
    expect(state.position.pixels, closeTo(220, .1));
    expect(host.subscriptions, 1);
    expect(host.calls.map((e) => e.$1), ['probe']);
    expect(t.takeException(), isNull);
  });
}

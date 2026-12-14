import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:tianxuan_flutter_frontend/browser/browser_bridge.dart';
import 'package:tianxuan_flutter_frontend/browser/browser_desk.dart';
import 'package:tianxuan_flutter_frontend/browser/settings_desk.dart';

const _name = 'top.wkbin.tianxuan.front/browser';
const _methods = MethodChannel(_name);
const _events = EventChannel('$_name-events');

class _Host {
  _Host() {
    messenger.setMockStreamHandler(
      _events,
      MockStreamHandler.inline(
        onListen: (arguments, events) {
          expect(arguments, {'v': 1});
          sink = events;
          subscriptions++;
        },
        onCancel: (_) => cancellations++,
      ),
    );
    messenger.setMockMethodCallHandler(_methods, (call) async {
      commands.add(call);
      if (reject) {
        throw PlatformException(
          code: 'failure',
          message: 'SECRET',
          details: 'SECRET',
        );
      }
      if (call.method == 'inspectHome') return {'v': 1, 'pause': 'unconfirmed'};
      return {'v': 1, 'accepted': true};
    });
    messenger.setMockMethodCallHandler(SystemChannels.platform_views, (
      call,
    ) async {
      if (call.method == 'create') {
        final args = call.arguments as Map;
        expect(args['viewType'], browserViewType);
        final params = args['params'] as Uint8List;
        expect(
          const StandardMessageCodec().decodeMessage(
            ByteData.sublistView(params),
          ),
          {'v': 1},
        );
        view = args['id'] as int;
        created++;
        return 42;
      }
      if (call.method == 'dispose') disposed++;
      if (call.method == 'resize') {
        final args = call.arguments as Map;
        return {'width': args['width'], 'height': args['height']};
      }
      return null;
    });
    controller.start();
  }

  final messenger =
      TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
  final controller = BrowserController();
  final commands = <MethodCall>[];
  late MockStreamHandlerEventSink sink;
  int subscriptions = 0;
  int cancellations = 0;
  int view = -1;
  int created = 0;
  int disposed = 0;
  bool reject = false;

  void page({
    int key = 1,
    bool inspect = false,
    String? origin,
    String status = 'ready',
  }) {
    sink.success({
      'v': 1,
      'kind': 'page',
      'status': status,
      'view': view,
      'active': status == 'ready' ? key : 0,
      'canBack': true,
      'canForward': true,
      'canInspectHome': inspect,
      'tabs': [
        if (status == 'ready') ...[
          {'key': 1, 'origin': origin ?? 'https://newtab.tianxuan.app'},
          {'key': 2, 'origin': 'https://example.invalid'},
        ],
      ],
    });
  }

  void environment({String phase = 'ready', int? percent}) {
    sink.success({
      'v': 1,
      'kind': 'environment',
      'phase': phase,
      'mode': 'PROOT',
      'downloadPercent': percent,
      'notifications': true,
      'overlay': false,
      'batteryExempt': null,
      'distros': [
        {
          'name': 'Alpine Linux',
          'manager': 'apk',
          'bytes': 1048576,
          'active': true,
        },
        {'name': 'Ubuntu', 'manager': 'apt', 'bytes': null, 'active': false},
      ],
    });
  }

  Widget ui(
    Widget pane, {
    double width = 740,
    double height = 540,
    double scale = 1,
  }) {
    return MaterialApp(
      home: Scaffold(
        body: MediaQuery(
          data: MediaQueryData(textScaler: TextScaler.linear(scale)),
          child: SizedBox(width: width, height: height, child: pane),
        ),
      ),
    );
  }

  Future<void> finish(WidgetTester tester) async {
    await tester.pumpWidget(const SizedBox.shrink());
    controller.dispose();
    await tester.pump();
    expect(subscriptions, cancellations);
    messenger.setMockMethodCallHandler(_methods, null);
    messenger.setMockMethodCallHandler(SystemChannels.platform_views, null);
    messenger.setMockStreamHandler(_events, null);
  }
}

void main() {
  testWidgets(
    'one platform lease, no automatic open, tabs and history stay bound',
    (tester) async {
      final host = _Host();
      host.controller.start();
      await tester.pumpWidget(
        host.ui(BrowserDesk(controller: host.controller)),
      );
      await tester.pumpAndSettle();
      expect(host.created, 1);
      expect(host.subscriptions, 1);
      host.page(status: 'empty');
      await tester.pumpAndSettle();
      expect(host.commands, isEmpty);
      await tester.tap(find.text('打开天玄起始页'));
      await tester.pumpAndSettle();
      expect(host.commands.single.method, 'newTab');
      expect(host.commands.single.arguments, {
        'v': 1,
        'view': host.view,
        'active': 0,
      });
      host.page();
      await tester.pumpAndSettle();
      await tester.tap(find.text('example.invalid'));
      await tester.pumpAndSettle();
      expect(host.commands.last.method, 'selectTab');
      expect(host.commands.last.arguments, {
        'v': 1,
        'view': host.view,
        'active': 1,
        'target': 2,
      });
      host.page(key: 2);
      await tester.pumpAndSettle();
      for (final action in {
        '后退': 'back',
        '前进': 'forward',
        '刷新': 'refresh',
      }.entries) {
        await tester.tap(find.byTooltip(action.key));
        await tester.pumpAndSettle();
        expect(host.commands.last.method, action.value);
        expect(host.commands.last.arguments, {
          'v': 1,
          'view': host.view,
          'active': 2,
        });
      }
      await tester.enterText(find.byType(TextField), 'about:blank');
      await tester.tap(find.byTooltip('打开网址'));
      await tester.pumpAndSettle();
      expect(host.commands.last.method, 'open');
      expect(host.commands.last.arguments, {
        'v': 1,
        'view': host.view,
        'active': 2,
        'url': 'about:blank',
      });
      expect(find.text('about:blank'), findsNothing);
      expect(host.created, 1);
      await host.finish(tester);
      expect(host.disposed, 1);
    },
  );

  testWidgets(
    'stale address edits and close confirmations cannot affect another tab',
    (tester) async {
      final host = _Host();
      await tester.pumpWidget(
        host.ui(BrowserDesk(controller: host.controller)),
      );
      await tester.pumpAndSettle();
      host.page();
      await tester.pumpAndSettle();
      await tester.enterText(find.byType(TextField), 'about:blank');
      host.page(key: 2);
      await tester.pumpAndSettle();
      await tester.tap(find.byTooltip('打开网址'));
      await tester.pump();
      expect(host.commands, isEmpty);
      await tester.tap(find.byTooltip('标签页操作'));
      await tester.pumpAndSettle();
      expect(find.text('查看起始页暂停状态'), findsNothing);
      await tester.tap(find.text('关闭当前标签'));
      await tester.pumpAndSettle();
      host.page();
      await tester.pumpAndSettle();
      await tester.tap(find.text('关闭标签'));
      await tester.pumpAndSettle();
      expect(host.commands, isEmpty);
      await host.finish(tester);
    },
  );

  testWidgets('only explicit inspection, no raw diagnostic or platform error', (
    tester,
  ) async {
    final host = _Host();
    await tester.pumpWidget(host.ui(BrowserDesk(controller: host.controller)));
    await tester.pumpAndSettle();
    host.page(inspect: true);
    await tester.pumpAndSettle();
    expect(host.commands, isEmpty);
    await tester.tap(find.byTooltip('标签页操作'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('查看起始页暂停状态'));
    await tester.pumpAndSettle();
    expect(host.commands.single.method, 'inspectHome');
    expect(find.textContaining('无法确认调试连接'), findsOneWidget);
    host.reject = true;
    await tester.tap(find.byTooltip('刷新'));
    await tester.pumpAndSettle();
    expect(find.textContaining('SECRET'), findsNothing);
    await host.finish(tester);
  });

  testWidgets('narrow large-text pane releases AndroidView while hidden', (
    tester,
  ) async {
    final host = _Host();
    Widget pane(bool visible) => host.ui(
      TickerMode(
        enabled: visible,
        child: BrowserDesk(controller: host.controller),
      ),
      width: 272,
      height: 402,
      scale: 1.8,
    );
    await tester.pumpWidget(pane(true));
    await tester.pumpAndSettle();
    host.page();
    await tester.pumpAndSettle();
    expect(find.byType(AndroidView), findsOneWidget);
    expect(tester.takeException(), isNull);
    await tester.pumpWidget(pane(false));
    await tester.pumpAndSettle();
    expect(find.byType(AndroidView), findsNothing);
    expect(host.disposed, 1);
    expect(host.commands, isEmpty);
    await host.finish(tester);
  });

  testWidgets(
    'read-only mode, real values, three-state permissions, one refresh',
    (tester) async {
      final host = _Host();
      await tester.pumpWidget(
        host.ui(SettingsDesk(controller: host.controller)),
      );
      host.environment();
      await tester.pumpAndSettle();
      for (final label in [
        'PRoot',
        '已就绪',
        'Alpine Linux',
        'Ubuntu',
        'apk · 1.0 MiB',
        '已开启',
        '未允许',
        '未知',
      ]) {
        expect(find.text(label), findsOneWidget);
      }
      expect(find.byType(Switch), findsNothing);
      expect(host.created, 0);
      expect(host.commands, isEmpty);
      await tester.tap(find.text('重新检查'));
      await tester.pumpAndSettle();
      expect(host.commands.single.method, 'refreshPermissions');
      expect(host.commands.single.arguments, {'v': 1});
      await host.finish(tester);
    },
  );

  testWidgets('unknown transfer remains indeterminate; 2% is not inflated', (
    tester,
  ) async {
    final host = _Host();
    await tester.pumpWidget(
      host.ui(
        SettingsDesk(controller: host.controller),
        width: 272,
        scale: 1.9,
      ),
    );
    host.environment(phase: 'initializing');
    await tester.pump();
    await tester.pump();
    expect(
      tester
          .widget<LinearProgressIndicator>(find.byType(LinearProgressIndicator))
          .value,
      isNull,
    );
    host.environment(phase: 'initializing', percent: 2);
    await tester.pumpAndSettle();
    expect(find.text('下载中 · 2%'), findsOneWidget);
    expect(
      tester
          .widget<LinearProgressIndicator>(find.byType(LinearProgressIndicator))
          .value,
      .02,
    );
    expect(tester.takeException(), isNull);
    await host.finish(tester);
  });

  testWidgets(
    'malformed or stale payloads drop state instead of echoing secrets',
    (tester) async {
      final host = _Host();
      await tester.pumpWidget(
        host.ui(SettingsDesk(controller: host.controller)),
      );
      host.environment();
      await tester.pumpAndSettle();
      host.view = 9;
      host.page(origin: 'https://example.invalid/private?token=SECRET');
      await tester.pumpAndSettle();
      expect(host.controller.offline, isTrue);
      expect(host.controller.environment, isNull);
      expect(host.controller.page, isNull);
      expect(find.textContaining('SECRET'), findsNothing);
      await tester.tap(find.text('重新连接'));
      await tester.pumpAndSettle();
      expect(host.subscriptions, 2);
      host.environment();
      await tester.pumpAndSettle();
      expect(host.controller.offline, isFalse);
      host.sink.success({'v': 2, 'kind': 'page'});
      await tester.pumpAndSettle();
      expect(host.controller.offline, isTrue);
      await host.finish(tester);
    },
  );
}

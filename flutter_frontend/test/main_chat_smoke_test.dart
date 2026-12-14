import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:tianxuan_flutter_frontend/main.dart' as product;

/// This test enters main() and the actual dock, using the production binary
/// codec. Only Android's host replies are fixtures; it is not a device test.
void main() {
  for (final size in const [Size(360, 800), Size(1280, 800)]) {
    testWidgets(
      'main: two-way v1 chat, local retrieval and workflow at $size',
      (t) async {
        t.view.devicePixelRatio = 1;
        t.view.physicalSize = size;
        addTearDown(t.view.resetPhysicalSize);
        addTearDown(t.view.resetDevicePixelRatio);
        final messenger =
            TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
        final calls = <String>[];
        final native = <String>[];
        var subscriptions = 0;
        const prefix = 'top.wkbin.tianxuan.front/';
        messenger.setMockStreamHandler(
          const EventChannel('top.wkbin.tianxuan.front/workspace-events'),
          MockStreamHandler.inline(
            onListen: (_, sink) => sink.success({
              'v': 1,
              'session': '10000000-0000-0000-0000-000000000001',
              'revision': 1,
              'projects': [],
              'selectedId': null,
              'folders': [],
              'entries': [],
              'page': 0,
              'hasNext': false,
              'preview': null,
            }),
          ),
        );
        messenger.setMockStreamHandler(
          const EventChannel('top.wkbin.tianxuan.front/browser-events'),
          MockStreamHandler.inline(
            onListen: (_, sink) =>
                sink.success({'v': 1, 'kind': 'unavailable'}),
          ),
        );
        messenger.setMockMethodCallHandler(
          const MethodChannel('top.wkbin.tianxuan.front/host'),
          (call) async {
            native.add(call.method);
            if (call.method == 'status') {
              return {
                'packageId': 'fixture',
                'availableMemoryBytes': 1024,
                'lowMemory': false,
              };
            }
            return null;
          },
        );
        messenger.setMockMethodCallHandler(
          const MethodChannel('top.wkbin.tianxuan.front/chat'),
          (call) async {
            calls.add(call.method);
            switch (call.method) {
              case 'probe':
                expect(call.arguments, {'v': 1});
                return {'v': 1, 'kind': 'ready'};
              case 'searchLocal':
                expect(call.arguments, {
                  'v': 1,
                  'id': 'paper',
                  'revision': 51,
                  'query': '标题',
                });
                return {
                  'v': 1,
                  'kind': 'matches',
                  'revision': 51,
                  'items': [
                    {'title': '原文.md', 'index': 1, 'excerpt': '原文查找成功'},
                  ],
                };
              default:
                throw PlatformException(code: 'unexpected');
            }
          },
        );
        messenger.setMockStreamHandler(
          EventChannel(prefix + 'chat-events'),
          MockStreamHandler.inline(
            onListen: (arguments, sink) {
              expect(arguments, {'v': 1});
              subscriptions++;
              sink.success({'v': 1, 'kind': 'reset'});
              sink.success({
                'v': 1,
                'kind': 'sessions',
                'selected': 's',
                'total': 1,
                'items': [
                  {
                    'id': 's',
                    'title': '会话名',
                    'state': 'COMPLETED',
                    'updated': 1800000000000,
                  },
                ],
              });
              sink.success({
                'v': 1,
                'kind': 'transcript',
                'owner': 's',
                'limited': false,
                'items': [
                  {'role': 'assistant', 'text': '文字正文', 'citations': []},
                ],
              });
              sink.success({
                'v': 1,
                'kind': 'documents',
                'total': 1,
                'revision': 51,
                'items': [
                  {'id': 'paper', 'title': '原文.md', 'chunks': 2},
                ],
              });
              sink.success({
                'v': 1,
                'kind': 'workflows',
                'selected': 'w',
                'total': 1,
                'items': [
                  {
                    'id': 'w',
                    'title': '示例工作流',
                    'active': 0,
                    'pending': 0,
                    'count': 1,
                    'builtin': false,
                  },
                ],
                'graph': {
                  'nodes': [
                    {
                      'title': '第一步',
                      'type': 'TRIGGER',
                      'x': 2.0,
                      'y': 10.0,
                      'state': null,
                    },
                  ],
                  'edges': [],
                },
              });
            },
          ),
        );

        Future<void> render() async {
          await t.pump();
          await t.pump(const Duration(milliseconds: 40));
          await t.pump(const Duration(milliseconds: 450));
          expect(t.takeException(), isNull);
        }

        Future<void> tap(Finder target) async {
          expect(target, findsOneWidget);
          await t.ensureVisible(target);
          await t.pump();
          await t.tap(target);
          await render();
        }

        // Each widget test restarts its virtual clock before Flutter warm-up.

        t.binding.resetEpoch();

        product.main();
        await render();
        await tap(find.byKey(const ValueKey('dock-tab-chat')));
        expect(find.text('文字正文'), findsOneWidget);
        await tap(find.text('知识库'));
        await tap(find.byKey(const ValueKey('book:paper')));
        await t.enterText(find.byKey(const Key('kb-query')), '标题');
        await render();
        await tap(find.byTooltip('本地检索'));
        expect(find.text('原文查找成功'), findsOneWidget);
        await tap(find.byKey(const ValueKey('dock-tab-workflow')));
        expect(find.byKey(const Key('workflow-canvas')), findsOneWidget);
        await tap(find.text('编辑、运行或审批请打开原工作台'));
        expect(native.where((m) => m == 'openNativeWorkbench'), hasLength(1));
        expect(calls, ['probe', 'searchLocal']);
        expect(subscriptions, 1);
        await t.pumpWidget(const SizedBox.shrink());
        await render();
      },
    );
  }
}

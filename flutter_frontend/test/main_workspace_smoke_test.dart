// Exercises the real Dart main() and widgets through the production channel names.
// Test only: native side is a deterministic channel fixture backed by a private
// temporary UTF-8 file. This is NOT evidence that an Android activity was launched.
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:tianxuan_flutter_frontend/main.dart' as product;

const _root = 'top.wkbin.tianxuan.front/';
const _session = '10000000-0000-0000-0000-000000000001';
const _project = '20000000-0000-0000-0000-000000000002';
const _entry = '30000000-0000-0000-0000-000000000003';
const _version = '40000000-0000-0000-0000-000000000004';
const _changed = '50000000-0000-0000-0000-000000000005';
const _label = '李白的项目🎨';
const _name = '演示·原件.md';
const _draft = '中文输入🌙\n天玄：原文不变→保存后核对';
Finder _id(String s) => find.byKey(ValueKey(s));

class _NativeFixture {
  final dir = Directory.systemTemp.createTempSync('tx-test-workspace-');
  late final File file = File('${dir.path}/$_name')..writeAsStringSync('这是原文');
  final messenger =
      TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
  final requests = <MethodCall>[];
  final hostCalls = <String>[];
  int revision = 1;
  bool selected = false;
  String? preview;
  int nativeReads = 0;

  Map<String, Object?> frame() => {
    'v': 1,
    'session': _session,
    'revision': revision,
    'projects': [
      {'id': _project, 'name': _label, 'type': 'FLUTTER', 'shared': false},
    ],
    'selectedId': selected ? _project : null,
    'folders': const <String>[],
    'entries': [
      if (selected && preview == null)
        {
          'id': _entry,
          'name': _name,
          'directory': false,
          'bytes': file.lengthSync(),
        },
    ],
    'page': 0,
    'hasNext': false,
    'preview': preview == null
        ? null
        : {'id': preview, 'name': _name, 'text': file.readAsStringSync()},
  };

  void connect() {
    expect(file.readAsStringSync(), '这是原文');
    messenger.setMockStreamHandler(
      const EventChannel('${_root}workspace-events'),
      MockStreamHandler.inline(
        onListen: (arguments, events) {
          events.success(frame());
        },
      ),
    );
    messenger.setMockStreamHandler(
      const EventChannel('${_root}browser-events'),
      MockStreamHandler.inline(
        onListen: (arguments, events) {
          // Simulate an unavailable native browser, not a successful web load.
          events.success({'v': 1, 'kind': 'unavailable'});
        },
      ),
    );
    messenger.setMockMethodCallHandler(const MethodChannel('${_root}chat'), (
      call,
    ) async {
      return null; // disconnected chat must not trap navigation or lose edits
    });
    messenger.setMockMethodCallHandler(
      const MethodChannel('${_root}workspace'),
      (call) async {
        requests.add(call);
        final args = call.arguments as Map;
        if (args['v'] != 1 ||
            args['session'] != _session ||
            args['revision'] != revision) {
          throw PlatformException(code: 'stale');
        }
        switch (call.method) {
          case 'select':
            if (args['projectId'] != _project)
              throw PlatformException(code: 'stale');
            selected = true;
          case 'open':
            if (!selected || args['entryId'] != _entry)
              throw PlatformException(code: 'stale');
            preview = _version;
          case 'save':
            if (preview != _version || args['previewId'] != _version) {
              throw PlatformException(code: 'stale');
            }
            file.writeAsStringSync(args['text'] as String, flush: true);
            preview = _changed;
          case 'back':
            preview = null;
          default:
            throw PlatformException(code: 'unexpected');
        }
        revision++;
        return frame();
      },
    );
    messenger.setMockMethodCallHandler(const MethodChannel('${_root}git'), (
      call,
    ) async {
      if (call.method != 'readChanges' ||
          call.arguments['projectId'] != _project) {
        throw PlatformException(code: 'stale');
      }
      return {
        'v': 1,
        'projectId': _project,
        'totalCount': 0,
        'stagedPreview': '',
        'changes': <Object>[],
      };
    });
    messenger.setMockMethodCallHandler(
      const MethodChannel('${_root}terminal'),
      (call) async {
        nativeReads++;
        throw PlatformException(code: 'no_session');
      },
    );
    messenger.setMockMethodCallHandler(const MethodChannel('${_root}host'), (
      call,
    ) async {
      hostCalls.add(call.method);
      if (call.method == 'status') {
        return {
          'packageId': 'top.wkbin.tianxuan.flutterpreview',
          'availableMemoryBytes': 123 * 1024 * 1024,
          'lowMemory': false,
        };
      }
      return null;
    });
  }

  void close() {
    if (file.existsSync()) file.deleteSync();
    if (dir.existsSync()) dir.deleteSync();
  }
}

Future<void> _render(WidgetTester t) async {
  await t.pump();
  await t.pump(const Duration(milliseconds: 32));
  await t.pump(const Duration(milliseconds: 400));
  expect(t.takeException(), isNull);
}

Future<void> _tap(WidgetTester t, Finder target) async {
  expect(target, findsOneWidget);
  await t.ensureVisible(target);
  await t.pump();
  await t.tap(target);
  await _render(t);
}

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();
  for (final size in const [
    Size(360, 800),
    Size(412, 915),
    Size(1280, 800),
    Size(1600, 1000),
  ]) {
    testWidgets(
      'actual Dart entry: original-file path, IME, retain, rotate, save at $size',
      (t) async {
        final native = _NativeFixture()..connect();
        addTearDown(native.close);
        t.view.devicePixelRatio = 1;
        t.view.physicalSize = size;
        addTearDown(t.view.reset);
        // Each widget test restarts its virtual clock before Flutter warm-up.
        t.binding.resetEpoch();
        product.main();
        await _render(t);
        expect(_id('dock-pane-workspace'), findsOneWidget);
        expect(
          _id(size.width < size.height ? 'dock-bottom' : 'dock-rail'),
          findsOneWidget,
        );
        expect(native.requests, isEmpty);
        await _tap(t, _id(_project));
        await _tap(t, _id(_entry));
        final editor = _id('workspace-editor');
        TextEditingController control() =>
            t.widget<TextField>(editor).controller!;
        expect(control().text, '这是原文');
        await t.showKeyboard(editor);
        t.view.viewInsets = FakeViewPadding(bottom: size.height * .35);
        t.testTextInput.updateEditingValue(
          const TextEditingValue(
            text: 'zhong',
            selection: TextSelection.collapsed(offset: 5),
            composing: TextRange(start: 0, end: 5),
          ),
        );
        await _render(t);
        expect(control().value.composing, const TextRange(start: 0, end: 5));
        t.testTextInput.updateEditingValue(
          TextEditingValue(
            text: _draft,
            selection: TextSelection.collapsed(offset: _draft.length),
          ),
        );
        await _render(t);
        expect(control().text, _draft);
        expect(control().value.composing.isValid, isFalse);
        expect(native.file.readAsStringSync(), '这是原文');
        t.view.viewInsets = FakeViewPadding.zero;
        await _render(t);
        await _tap(t, find.byTooltip('返回上一级'));
        await _tap(t, find.text('保留'));
        expect(control().text, _draft);
        t.view.physicalSize = Size(size.height, size.width);
        await _render(t);
        expect(control().text, _draft);
        t.view.physicalSize = size;
        await _render(t);
        for (final name in [
          'chat',
          'workflow',
          'git',
          'terminal',
          'browser',
          'settings',
          'workspace',
        ]) {
          await _tap(t, _id('dock-tab-$name'));
          expect(_id('dock-pane-$name'), findsOneWidget);
        }
        expect(
          native.nativeReads,
          0,
          reason: 'a terminal read must be requested explicitly',
        );
        expect(control().text, _draft);
        expect(native.file.readAsStringSync(), '这是原文');
        if (size.width > size.height) {
          final sameEditor = control();
          sameEditor.selection = const TextSelection(
            baseOffset: 1,
            extentOffset: 4,
          );
          final value = sameEditor.value;
          final rect = t.getRect(_id('dock-pane-workspace'));
          await _tap(t, _id('dock-solo-workspace'));
          expect(t.getRect(_id('dock-pane-workspace')), Offset.zero & size);
          await _tap(t, _id('dock-pair-workspace'));
          await _tap(t, _id('dock-add-chat'));
          expect(_id('dock-pane-chat'), findsOneWidget);
          expect(control(), same(sameEditor));
          expect(control().value, value);
          await _tap(t, _id('dock-solo-workspace'));
          expect(t.getRect(_id('dock-pane-workspace')), rect);
          expect(_id('dock-pane-chat'), findsNothing);
          expect(control(), same(sameEditor));
          expect(control().value, value);
          expect(native.requests.map((c) => c.method), ['select', 'open']);
        }
        await _tap(t, find.byTooltip('保存到原文件'));
        expect(native.file.readAsStringSync(), _draft);
        expect(native.requests.map((c) => c.method), [
          'select',
          'open',
          'save',
        ]);
        expect(native.requests.last.arguments, {
          'v': 1,
          'session': _session,
          'revision': 3,
          'previewId': _version,
          'text': _draft,
        });
        expect(find.byTooltip('复制草稿'), findsNothing);
        await _tap(t, find.byTooltip('返回上一级'));
        await _tap(t, _id(_entry));
        expect(control().text, _draft);
        await _tap(t, _id('dock-project'));
        expect(native.hostCalls, contains('openNativeWorkbench'));
        await t.pumpWidget(const SizedBox.shrink());
        await _render(t);
      },
    );
  }
}

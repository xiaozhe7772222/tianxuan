import 'dart:io' show Platform;

import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:tianxuan_flutter_ui/tianxuan_flutter_ui.dart';
import 'package:tianxuan_rewrite/session_sample.dart';
import 'package:tianxuan_rewrite/session_sample_panel.dart';

const _a = ChatSample.parallel;
const _b = ChatSample.verify;

// Independent wire fixtures: UABCR active, waiting for c; UAQ stopped.
const _frames = {
  3: [0x53034120, 0x53111000, 0x53223100, 0x53334650, 0x53443200],
  7: [0x57032000, 0x57111000, 0x57223530],
};

SampleReport _read(ChatSample sample, [SampleCall? call]) => SampleReport.check(
  sample,
  version: () => 1,
  lookup: () => call ?? (id, slot) => _frames[id]![slot],
);

Finder _key(String name) => find.byKey(ValueKey('preview.samples.$name'));
Finder _budget(String name) => find.byKey(ValueKey('preview.budget.$name'));
VoidCallback _open(WidgetTester tester, int id) =>
    tester.widget<OutlinedButton>(_key('open.$id')).onPressed!;
TextEditingController _field(WidgetTester tester, Finder finder) =>
    tester.widget<TextField>(finder).controller!;

Widget _pane(
  SampleReport Function(ChatSample) read, {
  bool visible = true,
  List<ChatSample> catalog = ChatSample.values,
  double scale = 1,
}) => MaterialApp(
  home: Scaffold(
    body: MediaQuery(
      data: MediaQueryData(textScaler: TextScaler.linear(scale)),
      child: SessionPreviewPane.withReader(
        read,
        visible: visible,
        catalog: catalog,
      ),
    ),
  ),
);

Future<void> _tap(WidgetTester tester, String name) async {
  await tester.ensureVisible(_key(name));
  await tester.pumpAndSettle();
  await tester.tap(_key(name));
  await tester.pumpAndSettle();
}

final class _Memory implements WorkspaceFiles {
  int lists = 0;
  int opens = 0;

  @override
  Future<DirectorySnapshot> list(String project, String directory) async {
    lists++;
    return DirectorySnapshot(const []);
  }

  @override
  Future<WorkspaceDocument> open(String project, String relativePath) async {
    opens++;
    throw WorkspaceFault.denied;
  }
}

void main() {
  setUp(() {
    TestWidgetsFlutterBinding.ensureInitialized()
        .handleAppLifecycleStateChanged(AppLifecycleState.resumed);
  });

  test(
    'closed 5/3-slot reads decode immutable source and receipt positions',
    () {
      final calls = <(int, int)>[];
      int read(int id, int slot) {
        calls.add((id, slot));
        return _frames[id]![slot];
      }

      final a = _read(_a, read).view!;
      final b = _read(_b, read).view!;
      expect(calls, [
        (3, 0),
        (3, 1),
        (3, 2),
        (3, 3),
        (3, 4),
        (7, 0),
        (7, 1),
        (7, 2),
      ]);
      expect((a.sample, a.prompt, a.latest), (_a, 0, 1));
      expect((b.sample, b.prompt, b.latest), (_b, null, null));
      expect(a.rows, [
        (source: 0, role: SampleRole.user, phase: null, result: null),
        (
          source: 1,
          role: SampleRole.tool,
          phase: SamplePhase.running,
          result: null,
        ),
        (
          source: 2,
          role: SampleRole.subagent,
          phase: SamplePhase.success,
          result: 4,
        ),
        (
          source: 3,
          role: SampleRole.tool,
          phase: SamplePhase.waiting,
          result: null,
        ),
      ]);
      expect(b.rows, [
        (source: 0, role: SampleRole.user, phase: null, result: null),
        (
          source: 1,
          role: SampleRole.tool,
          phase: SamplePhase.unknown,
          result: 2,
        ),
      ]);
      for (final view in [a, b]) {
        expect(view.rows.clear, throwsUnsupportedError);
        if (!Platform.isAndroid) {
          final blocked = SampleReport.android(view.sample);
          expect(blocked.issue, SampleIssue.unavailable);
          expect(blocked.view, isNull);
        }
      }
    },
  );

  test(
    'version and optional symbol failures never produce a built-in fallback',
    () {
      var lookups = 0;
      for (final version in <int Function()>[
        () => 0,
        () => 2,
        () => -1,
        () => throw StateError('no ABI'),
      ]) {
        final blocked = SampleReport.check(
          _a,
          version: version,
          lookup: () {
            lookups++;
            return null;
          },
        );
        expect(blocked.issue, SampleIssue.incompatible);
        expect(blocked.view, isNull);
      }
      expect(lookups, 0);
      for (final lookup in <SampleCall? Function()>[
        () => null,
        () => throw StateError('missing'),
      ]) {
        final blocked = SampleReport.check(
          _b,
          version: () => 1,
          lookup: lookup,
        );
        expect(blocked.issue, SampleIssue.missing);
        expect(blocked.view, isNull);
      }
    },
  );

  test('any damaged bit, high alias, wrong word or exception discards the entire frame', () {
    for (final sample in ChatSample.values) {
      final frame = _frames[sample.id]!;
      for (var bad = 0; bad < frame.length; bad++) {
        void reject(int Function() replace, SampleIssue reason) {
          var reads = 0;
          final result = _read(sample, (id, slot) {
            reads++;
            return slot == bad ? replace() : frame[slot];
          });
          expect(result.view, isNull);
          expect(result.issue, reason);
          expect(reads, bad + 1);
        }

        final actual = frame[bad];
        for (final word in [
          for (var bit = 0; bit < 32; bit++) actual ^ (1 << bit),
          actual + 0x100000000,
          actual - 0x100000000,
          ..._frames.values
              .expand((row) => row)
              .where((word) => word != actual),
          0,
          101,
          -3,
          -2147483648,
          2147483647,
        ]) {
          reject(() => word, SampleIssue.unexpected);
        }
        reject(() => -1, SampleIssue.rejected);
        reject(() => -2, SampleIssue.failed);
        reject(() => throw StateError('partial'), SampleIssue.failed);
      }
    }
  });

  testWidgets(
    'title search is local; explicit selection reads once and back preserves the filter',
    (tester) async {
      final calls = <ChatSample>[];
      SampleReport read(ChatSample sample) {
        calls.add(sample);
        return _read(sample);
      }

      await tester.pumpWidget(_pane(read));
      expect(find.text('本地会话预算预检'), findsOneWidget);
      await tester.enterText(_budget('ratio'), '81');
      await _tap(tester, 'list');
      expect(find.textContaining('没有真实对话'), findsOneWidget);
      expect(find.text(_a.title), findsOneWidget);
      expect(find.text(_b.title), findsOneWidget);
      for (final query in ['工具调用', '成功', '结果未知', '3', '7']) {
        await tester.enterText(_key('query'), query);
        await tester.pump();
        expect(find.text('没有匹配的会话标题。'), findsOneWidget);
        expect(find.text('暂无示例会话。'), findsNothing);
      }
      await _tap(tester, 'clear');
      expect(_field(tester, _key('query')).text, isEmpty);
      expect(_key('clear'), findsNothing);
      expect(_key('open.3'), findsOneWidget);
      expect(_key('open.7'), findsOneWidget);
      await tester.enterText(_key('query'), '  ');
      await tester.pump();
      expect(_key('open.3'), findsOneWidget);
      expect(_key('open.7'), findsOneWidget);
      const query = '  a · 并行  ';
      await tester.enterText(_key('query'), query);
      await tester.pump();
      expect(_key('open.3'), findsOneWidget);
      expect(_key('open.7'), findsNothing);
      expect(calls, isEmpty);
      await _tap(tester, 'open.3');
      expect(calls, [_a]);
      expect(_key('query'), findsNothing);
      expect(find.byType(TextField), findsNothing);
      for (final label in [
        '1 · 用户消息',
        '本轮起点',
        '2 · 工具调用',
        '进行中',
        '最近的进行中调用',
        '3 · 子代理调用',
        '成功',
        '对应第 5 条原始记录的回执',
        '4 · 工具调用',
        '等待中',
      ]) {
        expect(find.text(label), findsOneWidget);
      }
      expect(_key('row.4'), findsNothing);
      await _tap(tester, 'back');
      expect(_field(tester, _key('query')).text, query);
      expect(_key('row.0'), findsNothing);
      expect(_key('open.7'), findsNothing);
      await tester.enterText(_key('query'), 'b');
      await tester.pump();
      await _tap(tester, 'open.7');
      expect(find.text('结果未知，待核验'), findsOneWidget);
      expect(find.text('对应第 3 条原始记录的回执'), findsOneWidget);
      expect(find.textContaining('失败'), findsNothing);
      expect(find.text('本轮起点'), findsNothing);
      expect(find.text('进行中'), findsNothing);
      expect(_key('row.2'), findsNothing);
      await _tap(tester, 'back');
      await _tap(tester, 'budget');
      expect(_field(tester, _budget('ratio')).text, '81');
      expect(_budget('report'), findsNothing);
      expect(calls, [_a, _b]);
    },
  );

  testWidgets('no examples is not a failed title match or an automatic read', (
    tester,
  ) async {
    var calls = 0;
    await tester.pumpWidget(
      _pane((sample) {
        calls++;
        return _read(sample);
      }, catalog: const []),
    );
    await _tap(tester, 'list');
    expect(find.text('暂无示例会话。'), findsOneWidget);
    expect(find.text('没有匹配的会话标题。'), findsNothing);
    expect(_key('query'), findsNothing);
    expect(calls, 0);
  });

  testWidgets(
    'wrong sample, malformed tail, missing symbol and exceptions disclose no partial or stale rows',
    (tester) async {
      var step = 0;
      SampleReport read(ChatSample sample) => switch (step++) {
        0 => _read(sample),
        1 => _read(_b),
        2 => _read(sample, (id, slot) => slot == 4 ? -2 : _frames[id]![slot]),
        3 => SampleReport.check(sample, version: () => 1, lookup: () => null),
        _ => throw StateError('synthetic private detail'),
      };
      await tester.pumpWidget(_pane(read));
      await _tap(tester, 'list');
      await _tap(tester, 'open.3');
      expect(_key('row.3'), findsOneWidget);
      await _tap(tester, 'back');
      for (final issue in [
        SampleIssue.unexpected,
        SampleIssue.failed,
        SampleIssue.missing,
        SampleIssue.failed,
      ]) {
        await _tap(tester, 'open.3');
        expect(find.text(issue.message), findsOneWidget);
        expect(find.textContaining('private detail'), findsNothing);
        expect(_key('row.0'), findsNothing);
        expect(_key('row.3'), findsNothing);
        await _tap(tester, 'back');
        expect(_key('issue'), findsNothing);
      }
      expect(step, 5);
    },
  );

  testWidgets(
    'retire taps across edits, hidden panes, readers, repeated taps and disposal',
    (tester) async {
      final calls = <ChatSample>[];
      SampleReport read(ChatSample sample) {
        calls.add(sample);
        return _read(sample);
      }

      SampleReport other(ChatSample sample) => read(sample);
      await tester.pumpWidget(_pane(read));
      await _tap(tester, 'list');
      final query = _field(tester, _key('query'));
      final stale = _open(tester, 3);
      stale();
      query.text = 'B';
      query.clear();
      await tester.pumpAndSettle();
      stale();
      _open(tester, 7)();
      await tester.pumpWidget(_pane(read, visible: false));
      await tester.pumpWidget(_pane(read));
      _open(tester, 3)();
      await tester.pumpWidget(_pane(other));
      expect(calls, isEmpty);
      final live = _open(tester, 3);
      live();
      live();
      _open(tester, 7)();
      await tester.pumpAndSettle();
      expect(calls, [_a]);
      await tester.pumpWidget(_pane(other, visible: false));
      await tester.pumpWidget(_pane(other));
      live();
      await tester.pumpAndSettle();
      expect(_key('row.0'), findsNothing);
      final disposed = _open(tester, 7);
      disposed();
      await tester.pumpWidget(const SizedBox.shrink());
      disposed();
      await tester.pump();
      expect(calls, [_a]);
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets(
    'background, route cover and invalidation during a read cannot publish or retry',
    (tester) async {
      var count = 0;
      SampleReport read(ChatSample sample) {
        count++;
        _field(tester, _key('query')).text = 'B';
        return _read(sample);
      }

      await tester.pumpWidget(_pane(read));
      await _tap(tester, 'list');
      final stale = _open(tester, 3);
      stale();
      tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.inactive);
      tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.resumed);
      await tester.pumpAndSettle();
      stale();
      final nav = Navigator.of(tester.element(_key('query')));
      final covered = _open(tester, 7);
      covered();
      final pushed = nav.push<void>(
        MaterialPageRoute(builder: (_) => const Scaffold(body: Text('覆盖'))),
      );
      await tester.pumpAndSettle();
      nav.pop();
      await tester.pumpAndSettle();
      await pushed;
      covered();
      await tester.pumpAndSettle();
      expect(count, 0);
      await _tap(tester, 'open.3');
      expect(count, 1);
      expect(_key('row.0'), findsNothing);
      expect(_key('open.3'), findsNothing);
      expect(_key('open.7'), findsOneWidget);
    },
  );

  testWidgets(
    'lazy IDE mount neither opens a file nor keeps a detail when the pane is hidden',
    (tester) async {
      final files = _Memory();
      final controller = WorkspaceController(
        project: 'synthetic',
        files: files,
      );
      addTearDown(controller.dispose);
      final calls = <ChatSample>[];
      SampleReport read(ChatSample sample) {
        calls.add(sample);
        return _read(sample);
      }

      await tester.pumpWidget(
        MaterialApp(
          home: Scaffold(
            body: IdeShell(
              controller: controller,
              surfaces: IdeSurfaces(
                chat: (_, session) => SessionPreviewPane.withReader(
                  read,
                  visible: session.visible,
                ),
              ),
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();
      expect(
        find.byType(SessionPreviewPane, skipOffstage: false),
        findsNothing,
      );
      final chat = find.byKey(const ValueKey('ide.panel.chat'));
      await tester.tap(chat);
      await tester.pumpAndSettle();
      await _tap(tester, 'list');
      expect(calls, isEmpty);
      await _tap(tester, 'open.7');
      expect(_key('row.1'), findsOneWidget);
      await tester.tap(find.byKey(const ValueKey('ide.panel.editor')));
      await tester.pumpAndSettle();
      expect(_key('list'), findsNothing);
      await tester.tap(chat);
      await tester.pumpAndSettle();
      expect(_key('row.1'), findsNothing);
      expect(_key('open.7'), findsOneWidget);
      expect(calls, [_b]);
      expect((files.lists, files.opens), (1, 0));
      expect(controller.tabs, isEmpty);
      expect(tester.widget<IdeShell>(find.byType(IdeShell)).runtime, isNull);
      await tester.pumpWidget(const SizedBox.shrink());
    },
  );

  testWidgets(
    'narrow keyboard and 2x text keep list, results and return reachable without extra reads',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(280, 300);
      tester.view.viewInsets = const FakeViewPadding(bottom: 50);
      addTearDown(tester.view.resetViewInsets);
      addTearDown(tester.view.resetPhysicalSize);
      addTearDown(tester.view.resetDevicePixelRatio);
      var calls = 0;
      await tester.pumpWidget(
        _pane((sample) {
          calls++;
          return _read(sample);
        }, scale: 2),
      );
      await _tap(tester, 'list');
      await _tap(tester, 'open.3');
      await tester.ensureVisible(find.text('等待中'));
      await tester.pumpAndSettle();
      expect(find.text('等待中').hitTestable(), findsOneWidget);
      tester.view.resetViewInsets();
      tester.view.physicalSize = const Size(960, 520);
      await tester.pumpAndSettle();
      await _tap(tester, 'back');
      await _tap(tester, 'budget');
      expect(find.text('本地会话预算预检'), findsOneWidget);
      expect(calls, 1);
      expect(tester.takeException(), isNull);
    },
  );
}

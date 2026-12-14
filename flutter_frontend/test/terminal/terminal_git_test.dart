import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:tianxuan_flutter_frontend/terminal/git_diff.dart';
import 'package:tianxuan_flutter_frontend/terminal/git_pane.dart';
import 'package:tianxuan_flutter_frontend/terminal/terminal_desk.dart';

const _preview = '''已暂存改动：
- [修改] lib/main.dart

diff：
diff --git a/lib/main.dart b/lib/main.dart
--- a/lib/main.dart
+++ b/lib/main.dart
@@ -1,2 +1,3 @@
-红
+朱砂
+ink
 unmodified
''';

Map<String, Object> _git(
  String id, {
  String path = 'lib/main.dart',
  String preview = _preview,
  String kind = 'MODIFIED',
}) => {
  'v': 1,
  'projectId': id,
  'totalCount': 1,
  'stagedPreview': preview,
  'changes': [
    {'path': path, 'changeType': kind, 'staged': true},
  ],
};

Map<String, Object> _screen(String id) => {
  'v': 1,
  'projectId': id,
  'columns': 90,
  'lines': ['first viewport 🌐', '', '同步完成'],
  'hidden': [1],
};

Widget _host(
  Widget child, {
  double width = 360,
  double height = 540,
  double scale = 1,
  bool shown = true,
  bool rtl = false,
  Brightness brightness = Brightness.light,
}) => MaterialApp(
  theme: ThemeData(
    colorSchemeSeed: const Color(0xff944a32),
    brightness: brightness,
  ),
  home: Scaffold(
    body: MediaQuery(
      data: MediaQueryData(textScaler: TextScaler.linear(scale)),
      child: Directionality(
        textDirection: rtl ? TextDirection.rtl : TextDirection.ltr,
        child: SizedBox(
          width: width,
          height: height,
          child: TickerMode(enabled: shown, child: child),
        ),
      ),
    ),
  ),
);

class _Deferred implements TxGitSource {
  final requests = <Completer<TxGitSnapshot>>[];
  @override
  Future<TxGitSnapshot> read(String projectId) {
    final request = Completer<TxGitSnapshot>();
    requests.add(request);
    return request.future;
  }

  void finish(int index, String id, String file) => requests[index].complete(
    TxGitSnapshot(
      projectId: id,
      changes: [TxGitChange(file, TxGitKind.added, staged: true)],
      totalCount: 1,
      stagedPreview: '',
    ),
  );
}

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();
  final messenger =
      TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
  const git = ChannelGitSource.channel;
  const terminal = ChannelTerminalSource.channel;
  tearDown(() {
    messenger.setMockMethodCallHandler(git, null);
    messenger.setMockMethodCallHandler(terminal, null);
  });

  test('unified hunks number lines safely and retain marker-looking code', () {
    final lines = parseGitPreview(
      '--- a/file\n+++ b/file\n@@ -4,2 +6,2 @@ headline\n--- content\n+++ content\n same\n',
    );
    expect(lines.take(3).every((l) => l.kind == GitLineKind.header), isTrue);
    expect(lines[3].text, '-- content');
    expect(lines[3].before, 4);
    expect(lines[4].text, '++ content');
    expect(lines[4].after, 6);
    expect((lines[5].before, lines[5].after), (5, 7));
  });

  test(
    'split rows align unequal groups and never cross truncation boundaries',
    () {
      final pairs = splitGitPreview(parseGitPreview(_preview));
      expect(pairs.length, 7);
      expect((pairs[4].before?.text, pairs[4].after?.text), ('红', '朱砂'));
      expect((pairs[5].before?.text, pairs[5].after?.text), (null, 'ink'));
      expect((pairs[6].before?.before, pairs[6].after?.after), (2, 3));
      final clipped = parseGitPreview(
        '@@ -1,50 +1,30 @@\n-old\n…（该文件 diff 已截断）\n+++ b/file\n@@ -0,0 +1 @@\n+new',
      );
      expect(clipped[3].kind, GitLineKind.header);
      expect(clipped.last.after, 1);
      expect(parseGitPreview(''), isEmpty);
    },
  );

  test(
    'wire schema rejects drift, oversized previews and unsafe paths',
    () async {
      for (final packet in [
        _git('elsewhere'),
        _git('A')..['v'] = 2,
        _git('A', path: '../private'),
        _git('A', path: '/absolute'),
        _git('A', kind: 'renamed'),
        _git('A', preview: 'z' * 8001),
        _git('A')..['totalCount'] = 0,
        _git('A')
          ..['changes'] = List.filled(401, {
            'path': 'x',
            'changeType': 'ADDED',
            'staged': true,
          }),
      ]) {
        messenger.setMockMethodCallHandler(git, (_) async => packet);
        await expectLater(
          const ChannelGitSource().read('A'),
          throwsFormatException,
        );
      }
      for (final packet in [
        _screen('elsewhere'),
        _screen('A')..['columns'] = 0,
        _screen('A')..['hidden'] = [0],
        _screen('A')..['hidden'] = [-1],
        _screen('A')..['hidden'] = [1, 1],
        _screen('A')..['lines'] = List.filled(201, ''),
        _screen('A')..['lines'] = ['z' * 96001, ''],
      ]) {
        messenger.setMockMethodCallHandler(terminal, (_) async => packet);
        await expectLater(
          const ChannelTerminalSource().read('A'),
          throwsFormatException,
        );
      }
    },
  );

  testWidgets('null selection and hidden dock perform no reads', (
    tester,
  ) async {
    var n = 0;
    messenger.setMockMethodCallHandler(git, (_) async {
      n++;
      return _git('A');
    });
    await tester.pumpWidget(_host(const TxGitPane(projectId: null)));
    expect(find.textContaining('选择一个项目'), findsOneWidget);
    await tester.pumpWidget(
      _host(const TxGitPane(projectId: 'A'), shown: false),
    );
    await tester.pumpAndSettle();
    expect(n, 0);
    await tester.pumpWidget(_host(const TxGitPane(projectId: 'A')));
    await tester.pumpAndSettle();
    expect(n, 1);
    expect(find.text('lib/main.dart'), findsOneWidget);
    await tester.pumpWidget(
      _host(const TxGitPane(projectId: 'A'), shown: false),
    );
    expect(find.text('lib/main.dart', skipOffstage: false), findsNothing);
  });

  testWidgets('A → B → A ignores an older read even if project id is reused', (
    tester,
  ) async {
    final source = _Deferred();
    Future<void> display(String id) async {
      await tester.pumpWidget(_host(TxGitPane(projectId: id, source: source)));
      await tester.pump();
    }

    await display('A');
    await display('B');
    await display('A');
    expect(source.requests.length, 3);
    source.finish(2, 'A', 'fresh.dart');
    await tester.pumpAndSettle();
    source.finish(1, 'B', 'other.dart');
    source.finish(0, 'A', 'stale.dart');
    await tester.pumpAndSettle();
    expect(find.text('fresh.dart'), findsOneWidget);
    expect(find.text('stale.dart'), findsNothing);
    expect(find.text('other.dart'), findsNothing);
    await tester.tap(find.byTooltip('刷新'));
    await tester.pump();
    expect(find.text('fresh.dart'), findsNothing);
    source.finish(3, 'B', 'other.dart');
    await tester.pumpAndSettle();
    expect(find.text('other.dart'), findsNothing);
    expect(find.textContaining('不匹配'), findsOneWidget);
  });

  for (final width in [272.0, 780.0]) {
    testWidgets('git uses only selected ID, adaptive LTR diff at $width', (
      tester,
    ) async {
      final calls = <MethodCall>[];
      messenger.setMockMethodCallHandler(git, (call) async {
        calls.add(call);
        return _git('A', path: '目录/abc\u202ename\n.dart');
      });
      final narrow = width < 600;
      await tester.pumpWidget(
        _host(
          const TxGitPane(projectId: 'A', projectName: '项目'),
          rtl: true,
          width: width,
          scale: narrow ? 1.6 : 1,
          brightness: narrow ? Brightness.light : Brightness.dark,
        ),
      );
      await tester.pumpAndSettle();
      expect(calls.single.method, 'readChanges');
      expect(calls.single.arguments, {'v': 1, 'projectId': 'A'});
      expect(find.text(r'目录/abc\u202ename\u000a.dart'), findsOneWidget);
      expect(find.text('修改 · 含暂存改动'), findsOneWidget);
      await tester.ensureVisible(find.text('暂存预览'));
      await tester.tap(find.text('暂存预览'));
      await tester.pumpAndSettle();
      expect(find.textContaining(narrow ? '统一差异' : '并排对照'), findsOneWidget);
      final line = find.textContaining('朱砂', findRichText: true);
      if (narrow) {
        await tester.scrollUntilVisible(
          line,
          120,
          scrollable: find.byWidgetPredicate(
            (w) => w is Scrollable && w.axisDirection == AxisDirection.down,
          ),
        );
      }
      expect(line, findsOneWidget);
      expect(tester.widget<RichText>(line).textDirection, TextDirection.ltr);
      expect(find.text('修改前'), narrow ? findsNothing : findsOneWidget);
      expect(calls.length, 1);
      expect(tester.takeException(), isNull);
    });
  }

  testWidgets(
    'Git failures never print native details and are not a clean tree',
    (tester) async {
      messenger.setMockMethodCallHandler(git, (_) async {
        throw PlatformException(
          code: 'not_repository',
          message: '/fake/private/path',
        );
      });
      await tester.pumpWidget(_host(const TxGitPane(projectId: 'A')));
      await tester.pumpAndSettle();
      expect(find.textContaining('不是 Git 仓库'), findsOneWidget);
      expect(find.textContaining('/fake'), findsNothing);
      expect(find.text('工作区没有改动'), findsNothing);
      messenger.setMockMethodCallHandler(
        git,
        (_) async => _git('A')
          ..['totalCount'] = 0
          ..['changes'] = []
          ..['stagedPreview'] = '',
      );
      await tester.tap(find.text('重试'));
      await tester.pumpAndSettle();
      expect(find.text('工作区没有改动'), findsOneWidget);
    },
  );

  testWidgets(
    'large change set stays lazy, discloses the transmitted limit and conflict',
    (tester) async {
      messenger.setMockMethodCallHandler(
        git,
        (_) async => _git('A', preview: '')
          ..['totalCount'] = 978
          ..['changes'] = List.generate(
            400,
            (i) => {
              'path': 'file$i.dart',
              'changeType': i == 0 ? 'CONFLICT' : 'ADDED',
              'staged': true,
            },
          ),
      );
      await tester.pumpWidget(
        _host(const TxGitPane(projectId: 'A'), width: 272, height: 240),
      );
      await tester.pumpAndSettle();
      expect(find.textContaining('仅显示前 400'), findsOneWidget);
      expect(find.text('file0.dart'), findsOneWidget);
      expect(find.text('file399.dart', skipOffstage: false), findsNothing);
      expect(find.text('冲突'), findsOneWidget);
      await tester.tap(find.text('暂存预览'));
      await tester.pumpAndSettle();
      expect(find.textContaining('存在冲突'), findsOneWidget);
    },
  );

  testWidgets(
    'terminal is explicit, omits concealed rows and all scroll controls stay local',
    (tester) async {
      final calls = <MethodCall>[];
      messenger.setMockMethodCallHandler(terminal, (call) async {
        calls.add(call);
        return _screen('A');
      });
      const desk = TerminalDesk(projectId: 'A');
      await tester.pumpWidget(_host(desk, width: 272, rtl: true, scale: 1.6));
      await tester.pumpAndSettle();
      expect(calls, isEmpty);
      await tester.tap(find.text('查看当前屏'));
      await tester.pumpAndSettle();
      expect(calls.single.method, 'readScreen');
      expect(calls.single.arguments, {'v': 1, 'projectId': 'A'});
      expect(
        find.textContaining('first viewport', findRichText: true),
        findsOneWidget,
      );
      expect(find.textContaining('内容已隐藏', findRichText: true), findsOneWidget);
      expect(find.byType(EditableText), findsNothing);
      for (final key in ['放大快照文字', '快照向右滚动', '快照向下滚动']) {
        await tester.ensureVisible(find.byTooltip(key));
        await tester.pumpAndSettle();
        await tester.tap(find.byTooltip(key));
        await tester.pumpAndSettle();
      }
      expect(calls.length, 1);
      await tester.tap(find.byTooltip('隐藏快照'));
      await tester.pumpAndSettle();
      expect(
        find.textContaining('first viewport', findRichText: true),
        findsNothing,
      );
      await tester.tap(find.text('查看当前屏'));
      await tester.pumpAndSettle();
      await tester.pumpWidget(_host(desk, shown: false));
      await tester.pumpWidget(_host(desk));
      await tester.pumpAndSettle();
      expect(calls.length, 2);
      expect(find.text('查看当前屏'), findsOneWidget);
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets(
    'terminal clears on background, never restores a stale frame automatically',
    (tester) async {
      var calls = 0;
      messenger.setMockMethodCallHandler(terminal, (_) async {
        calls++;
        return _screen('A');
      });
      await tester.pumpWidget(_host(const TerminalDesk(projectId: 'A')));
      await tester.tap(find.text('查看当前屏'));
      await tester.pumpAndSettle();
      expect(find.textContaining('同步完成', findRichText: true), findsOneWidget);
      tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.inactive);
      await tester.pump();
      expect(find.textContaining('同步完成', findRichText: true), findsNothing);
      tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.resumed);
      await tester.pumpAndSettle();
      expect(find.text('查看当前屏'), findsOneWidget);
      expect(calls, 1);
    },
  );
}

import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:tianxuan_flutter_ui/tianxuan_flutter_ui.dart' show IdeShell;
import 'package:tianxuan_rewrite/fixture_workspace.dart';
import 'package:tianxuan_rewrite/main.dart' show TianXuanPreview;
import 'package:tianxuan_rewrite/workspace_selftest.dart';
import 'package:tianxuan_rewrite/workspace_selftest_button.dart';

const _codes = {1: 101, 2: 102, 3: 103, 4: 104, 5: 105};

WorkspaceSelftest _run(WorkspaceSampleCall call) =>
    WorkspaceSelftest.check(version: () => 1, lookup: () => call);

WorkspaceSelftest _absent() =>
    WorkspaceSelftest.check(version: () => 1, lookup: () => null);

Finder _key(String name) => find.byKey(ValueKey('preview.selftest.$name'));

Widget _panel(WorkspaceSelftest Function() run) =>
    MaterialApp(home: Scaffold(body: WorkspaceSelftestButton.withRunner(run)));

void _expectRows(WidgetTester tester, List<String> expected) {
  expect(expected, hasLength(5));
  for (var i = 0; i < expected.length; i++) {
    expect(tester.widget<Text>(_key('result.${i + 1}')).data, expected[i]);
  }
}

void main() {
  test('no optional symbol lookup or execution before a valid task ABI', () {
    var lookups = 0;
    for (final version in <int Function()>[
      () => -1,
      () => 0,
      () => 2,
      () => throw StateError('missing ABI'),
    ]) {
      final report = WorkspaceSelftest.check(
        version: version,
        lookup: () {
          lookups++;
          return (id) => _codes[id]!;
        },
      );
      expect(report.block, SelftestBlock.incompatible);
      expect(report.passed, 0);
      for (final sample in WorkspaceSample.values) {
        expect(report.outcome(sample), SampleOutcome.skipped);
      }
    }
    expect(lookups, 0);
  });

  test('an absent or throwing lookup never fabricates any check', () {
    for (final report in [
      _absent(),
      WorkspaceSelftest.check(
        version: () => 1,
        lookup: () => throw ArgumentError('missing symbol'),
      ),
    ]) {
      expect(report.block, SelftestBlock.missing);
      expect(report.passed, 0);
      for (final sample in WorkspaceSample.values) {
        expect(report.outcome(sample), SampleOutcome.skipped);
      }
    }
  });

  test('exact id/code pairs only, wrong positives and both sentinels fail', () {
    expect(WorkspaceSample.values.map((v) => v.id), [1, 2, 3, 4, 5]);
    expect(WorkspaceSample.values.map((v) => v.expected), [
      101,
      102,
      103,
      104,
      105,
    ]);
    for (final target in WorkspaceSample.values) {
      for (final code in [
        -2147483648,
        -2,
        -1,
        0,
        1,
        100,
        101,
        102,
        103,
        104,
        105,
        106,
        2147483647,
      ]) {
        final called = <int>[];
        final report = _run((id) {
          called.add(id);
          return id == target.id ? code : _codes[id]!;
        });
        expect(called, [1, 2, 3, 4, 5]);
        expect(report.block, isNull);
        final ok = code == _codes[target.id];
        expect(report.passed, ok ? 5 : 4);
        for (final sample in WorkspaceSample.values) {
          final wanted = sample != target || ok
              ? SampleOutcome.passed
              : code == -1
              ? SampleOutcome.unknown
              : code == -2
              ? SampleOutcome.failed
              : SampleOutcome.mismatch;
          expect(report.outcome(sample), wanted);
        }
      }
    }
  });

  test('one failed call never skips, relabels or approves any other row', () {
    for (final target in WorkspaceSample.values) {
      final called = <int>[];
      final report = _run((id) {
        called.add(id);
        if (id == target.id) throw StateError('synthetic failure');
        return _codes[id]!;
      });
      expect(called, [1, 2, 3, 4, 5]);
      expect(report.passed, 4);
      expect(report.outcome(target), SampleOutcome.interrupted);
    }
  });

  testWidgets(
    'nothing runs before the explicit button; rebuilds do not re-run',
    (tester) async {
      var runs = 0;
      WorkspaceSelftest execute() {
        runs++;
        return runs == 1 ? _run((id) => _codes[id]!) : _absent();
      }

      await tester.pumpWidget(_panel(execute));
      await tester.pumpAndSettle();
      expect(runs, 0);
      expect(_key('dialog'), findsNothing);
      final button = _key('run');
      expect(button.hitTestable(), findsOneWidget);
      final oldAction = tester.widget<TextButton>(button).onPressed!;
      await tester.tap(button);
      await tester.pumpAndSettle();
      expect(runs, 1);
      expect(find.text('符合预期：5 / 5'), findsOneWidget);
      expect(find.textContaining('不读取或修改现有项目'), findsOneWidget);
      expect(find.text('1. 三条记录的排序和七个字段'), findsOneWidget);
      expect(find.text('2. 重读成功，列表为空'), findsOneWidget);
      expect(find.text('3. 重读失败时不展示结果'), findsOneWidget);
      expect(find.text('4. 拒绝把重读失败当作空列表'), findsOneWidget);
      expect(find.text('5. 第三次登记失败时不展示部分列表'), findsOneWidget);
      _expectRows(tester, List.filled(5, '符合预期'));
      oldAction(); // The original page is covered by the current dialog.
      await tester.pumpWidget(_panel(execute));
      await tester.pumpAndSettle();
      expect(runs, 1);
      await tester.tap(_key('close'));
      await tester.pumpAndSettle();
      expect(_key('dialog'), findsNothing);
      await tester.tap(button);
      await tester.pumpAndSettle();
      expect(runs, 2);
      expect(find.text('未运行：当前预览库没有自检入口。'), findsOneWidget);
      expect(find.textContaining('5 / 5'), findsNothing);
      _expectRows(tester, List.filled(5, '未运行'));
      await tester.tap(_key('close'));
      await tester.pumpAndSettle();
      await tester.pumpWidget(const SizedBox.shrink());
      oldAction(); // Disposed source.
      expect(runs, 2);
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets('mixed failures remain distinct without leaking exception text', (
    tester,
  ) async {
    await tester.pumpWidget(
      _panel(
        () => _run(
          (id) => switch (id) {
            1 => 101,
            2 => 105,
            3 => -1,
            4 => -2,
            _ => throw StateError('never show diagnostic details'),
          },
        ),
      ),
    );
    await tester.tap(_key('run'));
    await tester.pumpAndSettle();
    expect(find.text('符合预期：1 / 5'), findsOneWidget);
    _expectRows(tester, ['符合预期', '结果不符', '编号无效', '回放未通过', '调用失败']);
    expect(find.textContaining('never show'), findsNothing);
    expect(tester.takeException(), isNull);
  });

  testWidgets(
    'compact large-text keyboard window keeps all five rows and close accessible',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(360, 640);
      tester.platformDispatcher.textScaleFactorTestValue = 2;
      tester.view.viewInsets = const FakeViewPadding(bottom: 380);
      addTearDown(tester.view.resetDevicePixelRatio);
      addTearDown(tester.view.resetPhysicalSize);
      addTearDown(tester.view.resetViewInsets);
      addTearDown(tester.platformDispatcher.clearTextScaleFactorTestValue);
      var calls = 0;
      await tester.pumpWidget(
        _panel(
          () => _run((id) {
            calls++;
            return _codes[id]!;
          }),
        ),
      );
      expect(find.byTooltip('内置合成自检'), findsOneWidget);
      await tester.tap(_key('run'));
      await tester.pumpAndSettle();
      expect(calls, 5);
      expect(_key('close').hitTestable(), findsOneWidget);
      for (var i = 1; i <= 5; i++) {
        final row = _key('result.$i');
        await tester.ensureVisible(row);
        await tester.pumpAndSettle();
        expect(row.hitTestable(), findsOneWidget);
      }
      tester.view.resetViewInsets();
      await tester.pumpAndSettle();
      expect(calls, 5);
      await tester.tap(_key('close'));
      await tester.pumpAndSettle();
      expect(_key('dialog'), findsNothing);
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets(
    'the real preview keeps the task label, counters and editor independent',
    (tester) async {
      await tester.binding.setSurfaceSize(const Size(1200, 760));
      addTearDown(() => tester.binding.setSurfaceSize(null));
      final area = (await tester.runAsync(
        () => Directory.systemTemp.createTemp('tx-selftest-preview-'),
      ))!;
      addTearDown(() async {
        if (await area.exists()) await area.delete(recursive: true);
      });
      final files = (await tester.runAsync(
        () => IOOverrides.runZoned(
          FixtureWorkspace.create,
          getSystemTempDirectory: () => area,
        ),
      ))!;
      const status = 'Rust 任务策略已加载';
      await tester.pumpWidget(
        TianXuanPreview(files: files, nativeStatus: status),
      );
      final shell = tester.widget<IdeShell>(find.byType(IdeShell));
      for (
        var tick = 0;
        tick < 200 && shell.controller.snapshot == null;
        tick++
      ) {
        await tester.runAsync(
          () => Future<void>.delayed(const Duration(milliseconds: 2)),
        );
        await tester.pump(const Duration(milliseconds: 16));
      }
      final snapshot = shell.controller.snapshot;
      expect(snapshot, isNotNull);
      expect(shell.runtime, isNull);
      expect(_key('dialog'), findsNothing);
      expect(_key('run').hitTestable(), findsOneWidget);
      await tester.tap(_key('run'));
      await tester.pumpAndSettle();
      expect(find.text('未运行：无法加载当前 Android 预览库。'), findsOneWidget);
      _expectRows(tester, List.filled(5, '未运行'));
      await tester.tap(_key('close'));
      await tester.pumpAndSettle();
      expect(find.text('迁移预览 · 仅操作隔离示例 · $status'), findsOneWidget);
      expect(find.text('本次临时示例 · 打开 0 次 · 保存修改 0 次'), findsOneWidget);
      expect(shell.controller.snapshot, same(snapshot));
      expect(shell.controller.tabs, isEmpty);
      expect(tester.takeException(), isNull);
      await tester.pumpWidget(const SizedBox.shrink());
    },
    skip: Platform.isAndroid,
  );
}

import 'dart:io';

import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:tianxuan_flutter_ui/tianxuan_flutter_ui.dart';
import 'package:tianxuan_rewrite/fixture_evidence.dart';
import 'package:tianxuan_rewrite/fixture_workspace.dart';
import 'package:tianxuan_rewrite/main.dart' show TianXuanPreview;

typedef _Example = ({FixtureWorkspace files, File readme});

Finder _key(String key) => find.byKey(ValueKey(key));

Future<_Example> _example(WidgetTester tester) async {
  final area = (await tester.runAsync(
    () => Directory.systemTemp.createTemp('tx-fixture-footer-'),
  ))!;
  addTearDown(() async {
    if (await area.exists()) await area.delete(recursive: true);
  });
  return (await tester.runAsync(() async {
    final files = await IOOverrides.runZoned(
      FixtureWorkspace.create,
      getSystemTempDirectory: () => area,
    );
    final child = await area.list(followLinks: false).single;
    return (files: files, readme: File('${child.path}/README.md'));
  }))!;
}

// The real fixture uses asynchronous disk I/O. Yield to the host event loop
// between frames; do not interpret a settled animation as file completion.
Future<void> _until(WidgetTester tester, bool Function() ready) async {
  for (var tick = 0; tick < 200; tick++) {
    await tester.pump(const Duration(milliseconds: 16));
    if (ready()) return;
    await tester.runAsync(
      () => Future<void>.delayed(const Duration(milliseconds: 2)),
    );
  }
  fail('The fixture operation did not finish');
}

Future<WorkspaceController> _show(
  WidgetTester tester,
  _Example example, {
  String status = '原生策略未验证',
}) async {
  await tester.pumpWidget(
    TianXuanPreview(files: example.files, nativeStatus: status),
  );
  final shell = tester.widget<IdeShell>(find.byType(IdeShell));
  expect(shell.runtime, isNull);
  await _until(tester, () => shell.controller.snapshot != null);
  return shell.controller;
}

void _counts(WidgetTester tester, int opened, int changed) {
  final label = tester.widget<Text>(_key('preview.fixtureCounts'));
  expect(label.data, '本次临时示例 · 打开 $opened 次 · 保存修改 $changed 次');
}

Future<void> _open(WidgetTester tester, WorkspaceController work) async {
  await tester.tap(_key('ide.file.README.md'));
  await _until(tester, () => work.current?.ready == true);
}

Future<void> _editAndSave(
  WidgetTester tester,
  WorkspaceController work,
  String text,
) async {
  await tester.enterText(_key('ide.text'), text);
  await tester.pump();
  expect(work.current!.dirty, isTrue);
  await tester.tap(_key('ide.save'));
  await _until(tester, () => !work.writing);
}

void main() {
  testWidgets(
    'the actual preview counts fresh opens and changed saves, never permissions',
    (tester) async {
      await tester.binding.setSurfaceSize(const Size(1200, 760));
      addTearDown(() => tester.binding.setSurfaceSize(null));
      final example = await _example(tester);
      final work = await _show(tester, example);
      _counts(tester, 0, 0);
      expect(find.text('迁移预览 · 仅操作隔离示例 · 原生策略未验证'), findsOneWidget);

      await _open(tester, work);
      _counts(tester, 1, 0);
      await _open(tester, work); // cached tab
      expect(await work.save(work.current!), isTrue); // clean editor
      await tester.pump();
      _counts(tester, 1, 0);

      const text = '仅示例内的真实修改 🧪';
      await _editAndSave(tester, work, text);
      expect(work.current!.savedText, text);
      expect(await tester.runAsync(() => example.readme.readAsString()), text);
      _counts(tester, 1, 1); // the two internal conflict reads were not counted
      await tester.tap(_key('ide.close'));
      await tester.pump();
      await _open(tester, work);
      expect(work.current!.text.text, text);
      _counts(tester, 2, 1);

      await tester.tap(_key('ide.runtime'));
      await tester.pumpAndSettle();
      expect(find.text('尚未收到宿主检测结果'), findsOneWidget);
      expect(
        tester
            .widget<RuntimeCapabilitiesPanel>(
              find.byType(RuntimeCapabilitiesPanel),
            )
            .evidence,
        isNull,
      );
      expect(_key('runtime.projectRead'), findsNothing);
      expect(_key('runtime.projectWrite'), findsNothing);
      expect(_key('ide.runtime.refresh'), findsNothing);
      await tester.tap(_key('ide.runtime.close'));
      await tester.pumpAndSettle();
      _counts(tester, 2, 1);
    },
  );

  testWidgets(
    'read rejection and conflicted replacement leave no invented successes',
    (tester) async {
      await tester.binding.setSurfaceSize(const Size(1200, 760));
      addTearDown(() => tester.binding.setSurfaceSize(null));
      final example = await _example(tester);
      final work = await _show(tester, example);
      final file = example.readme;
      final original = (await tester.runAsync(() => file.readAsBytes()))!;
      await tester.runAsync(() => file.writeAsBytes([0xff], flush: true));
      await tester.tap(_key('ide.file.README.md'));
      await _until(tester, () => work.current?.fault == WorkspaceFault.nonText);
      _counts(tester, 0, 0);

      await tester.runAsync(() => file.writeAsBytes(original, flush: true));
      await _open(tester, work);
      _counts(tester, 1, 0);
      await tester.runAsync(
        () => file.writeAsString('external change', flush: true),
      );
      await _editAndSave(tester, work, 'draft stays here');
      expect(work.current!.fault, WorkspaceFault.conflict);
      expect(work.current!.dirty, isTrue);
      expect(work.current!.text.text, 'draft stays here');
      expect(
        await tester.runAsync(() => file.readAsString()),
        'external change',
      );
      _counts(tester, 1, 0);
    },
  );

  testWidgets(
    'a committed snapshot still counts when the user already has a newer draft',
    (tester) async {
      final example = await _example(tester);
      final work = await _show(tester, example);
      await _open(tester, work);
      final buffer = work.current!;
      buffer.text.text = 'snapshot to commit';
      final result = work.save(buffer);
      expect(work.writing, isTrue);
      _counts(tester, 1, 0);
      buffer.text.text = 'a different unsaved draft';
      await _until(tester, () => !work.writing);
      expect(await result, isFalse);
      expect(buffer.savedText, 'snapshot to commit');
      expect(buffer.text.text, 'a different unsaved draft');
      expect(buffer.dirty, isTrue);
      expect(
        await tester.runAsync(() => example.readme.readAsString()),
        buffer.savedText,
      );
      _counts(tester, 1, 1);
    },
  );

  testWidgets(
    'normal rebuild keeps a session; a different same-named example gets a fresh editor and totals',
    (tester) async {
      final a = await _example(tester);
      final b = await _example(tester);
      final original = await _show(tester, a);
      final first = original.files as FixtureEvidenceFiles;
      await _open(tester, original);
      await _editAndSave(tester, original, 'only in A');
      original.current!.text.text = 'local draft';
      final retained = await _show(tester, a, status: '原生库未就绪');
      expect(retained, same(original));
      expect(retained.current!.text.text, 'local draft');
      _counts(tester, 1, 1);

      final replacement = await _show(tester, b);
      final second = replacement.files as FixtureEvidenceFiles;
      expect(replacement, isNot(same(original)));
      expect(first.binding.active, isFalse);
      expect(second.binding.active, isTrue);
      expect(replacement.current, isNull);
      _counts(tester, 0, 0);
      // A late read on the detached source cannot increment either current count.
      final old = await tester.runAsync(
        () => first.open(FixtureWorkspace.project, 'README.md'),
      );
      expect(old!.text, 'only in A');
      await tester.pump();
      _counts(tester, 0, 0);
      await _open(tester, replacement);
      expect(replacement.current!.text.text, isNot('only in A'));
      _counts(tester, 1, 0);
      await tester.pumpWidget(const SizedBox.shrink());
      expect(second.binding.active, isFalse);
    },
  );

  testWidgets(
    'large text and a narrow keyboard viewport leave the footer scrollable',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(360, 640);
      tester.platformDispatcher.textScaleFactorTestValue = 2;
      addTearDown(tester.view.resetDevicePixelRatio);
      addTearDown(tester.view.resetPhysicalSize);
      addTearDown(tester.view.resetViewInsets);
      addTearDown(tester.platformDispatcher.clearTextScaleFactorTestValue);
      final example = await _example(tester);
      final work = await _show(tester, example);
      await _open(tester, work);
      _counts(tester, 1, 0);
      final counts = _key('preview.fixtureCounts');
      final scroller = find.ancestor(
        of: counts,
        matching: find.byType(SingleChildScrollView),
      );
      expect(scroller, findsOneWidget);
      expect(
        tester.getSize(counts).width,
        greaterThan(tester.getSize(scroller).width),
      );
      await tester.drag(scroller, const Offset(-1800, 0));
      await tester.pumpAndSettle();
      final native = find.text('迁移预览 · 仅操作隔离示例 · 原生策略未验证');
      // At 2x the native status itself can be wider than the viewport. Verify
      // that its trailing edge is reachable, not that its centre stays visible.
      expect(
        tester.getRect(native).right,
        closeTo(tester.getRect(scroller).right, 1),
      );
      expect(native.hitTestable(at: const Alignment(0.8, 0)), findsOneWidget);
      await tester.drag(scroller, const Offset(1800, 0));
      await tester.pumpAndSettle();
      expect(
        tester.getRect(counts).left,
        closeTo(tester.getRect(scroller).left, 1),
      );
      tester.view.viewInsets = const FakeViewPadding(bottom: 380);
      await tester.pump();
      expect(_key('ide.text'), findsOneWidget);
      expect(tester.takeException(), isNull);
      tester.view.resetViewInsets();
      await tester.pump();
      _counts(tester, 1, 0);
      expect(tester.takeException(), isNull);
    },
  );
}

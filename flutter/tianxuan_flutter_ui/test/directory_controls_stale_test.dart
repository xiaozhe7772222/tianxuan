import 'dart:async';

import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:tianxuan_flutter_ui/tianxuan_flutter_ui.dart';

class _Directories implements WorkspaceFiles {
  final listed = <String>[];
  final opened = <String>[];
  bool fail = false;
  final directory = DirectorySnapshot(const [WorkspaceEntry('visible.txt')]);
  Completer<DirectorySnapshot>? pending;

  @override
  Future<DirectorySnapshot> list(String project, String directory) async {
    listed.add(directory);
    if (fail) throw WorkspaceFault.listing;
    return pending?.future ?? this.directory;
  }

  @override
  Future<WorkspaceDocument> open(String project, String relativePath) async {
    opened.add(relativePath);
    throw WorkspaceFault.opening;
  }
}

void main() {
  late _Directories files;
  late WorkspaceController work;

  Future<void> mount(WidgetTester tester, {bool failed = false}) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(1080, 720);
    files = _Directories()..fail = failed;
    work = WorkspaceController(project: 'desk', files: files);
    addTearDown(() {
      work.dispose();
      tester.view.resetPhysicalSize();
      tester.view.resetDevicePixelRatio();
    });
    await work.browse('src');
    await tester.pumpWidget(MaterialApp(home: IdeShell(controller: work)));
    await tester.pumpAndSettle();
    expect(files.listed, ['src']);
    expect(work.directory, 'src');
    expect(work.listFault, failed ? WorkspaceFault.listing : null);
    expect(files.opened, isEmpty);
  }

  void unchanged(WidgetTester tester) {
    expect(files.listed, ['src', 'other/leaf']);
    expect(work.directory, 'other/leaf');
    expect(work.snapshot, same(files.directory));
    expect(files.opened, isEmpty);
    expect(work.tabs, isEmpty);
    expect(tester.takeException(), isNull);
  }

  for (final (name, target) in [
    ('up', find.byTooltip('上一级')),
    ('refresh', find.byTooltip('刷新目录')),
    ('retry', find.text('重试')),
  ]) {
    testWidgets(
      '$name from the old directory cannot redirect after navigation before paint',
      (tester) async {
        await mount(tester, failed: name == 'retry');
        files.fail = false;
        await work.browse('other/leaf');
        expect(target.hitTestable(), findsOneWidget);
        await tester.tap(target);
        await tester.pumpAndSettle();
        unchanged(tester);
      },
    );
  }

  for (final (name, target) in [
    ('up', find.byTooltip('上一级')),
    ('refresh', find.byTooltip('刷新目录')),
  ]) {
    testWidgets('a held $name cannot transfer to the newly painted folder', (
      tester,
    ) async {
      await mount(tester);
      final point = tester.getCenter(target);
      final press = await tester.startGesture(point);
      await tester.pump(const Duration(milliseconds: 25));
      await work.browse('other/leaf');
      await tester.pump();
      expect(find.text('other/leaf'), findsOneWidget);
      expect(tester.getRect(target).contains(point), isTrue);
      await press.up();
      await tester.pumpAndSettle();
      unchanged(tester);
    });
  }

  testWidgets(
    'a stale refresh cannot duplicate a pending listing on another folder',
    (tester) async {
      await mount(tester);
      final gate = files.pending = Completer<DirectorySnapshot>();
      final reading = work.browse('other/leaf');
      expect(work.loading, isTrue);
      await tester.tap(find.byTooltip('刷新目录'));
      gate.complete(files.directory);
      await reading;
      await tester.pumpAndSettle();
      unchanged(tester);
    },
  );

  testWidgets(
    'a second failure in the same folder cannot revive an earlier retry',
    (tester) async {
      await mount(tester, failed: true);
      await work.refresh();
      expect(work.listFault, WorkspaceFault.listing);
      await tester.tap(find.text('重试'));
      await tester.pumpAndSettle();
      expect(files.listed, ['src', 'src']);
      expect(files.opened, isEmpty);
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets('a replaced project cannot invoke a captured directory refresh', (
    tester,
  ) async {
    await mount(tester);
    final refresh = tester
        .widget<IconButton>(
          find.widgetWithIcon(IconButton, Icons.refresh_rounded),
        )
        .onPressed!;
    final other = _Directories();
    final replacement = WorkspaceController(
      project: work.project,
      files: other,
    );
    addTearDown(replacement.dispose);
    await replacement.browse('src');
    await tester.pumpWidget(
      MaterialApp(home: IdeShell(controller: replacement)),
    );
    await tester.pumpAndSettle();
    refresh();
    await tester.pumpAndSettle();
    expect(files.listed, ['src']);
    expect(other.listed, ['src']);
    expect(files.opened, isEmpty);
    expect(other.opened, isEmpty);
    expect(tester.takeException(), isNull);
  });
}

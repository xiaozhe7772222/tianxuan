import 'dart:async';

import 'package:flutter/services.dart' show LogicalKeyboardKey;
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:tianxuan_flutter_ui/tianxuan_flutter_ui.dart';

import 'support/memory_files.dart';

Finder get _up => find.widgetWithIcon(IconButton, Icons.arrow_upward_rounded);
Finder get _refresh => find.widgetWithIcon(IconButton, Icons.refresh_rounded);
Finder get _retry => find.widgetWithText(TextButton, '重试');

class _Folders implements WorkspaceFiles {
  final files = MemoryFiles();
  final listed = <String>[];
  bool fail = false;
  Completer<DirectorySnapshot>? gate;

  @override
  Future<DirectorySnapshot> list(String project, String directory) async {
    listed.add(directory);
    if (fail) throw WorkspaceFault.listing;
    final waiting = gate;
    if (waiting != null) return waiting.future;
    return files.list(project, directory);
  }

  @override
  Future<WorkspaceDocument> open(String project, String relativePath) =>
      files.open(project, relativePath);
}

bool _inside(Finder target) {
  final node = FocusManager.instance.primaryFocus?.context;
  if (node == null || target.evaluate().isEmpty) return false;
  final root = target.evaluate().single;
  var inside = identical(root, node);
  node.visitAncestorElements((ancestor) {
    inside = inside || identical(root, ancestor);
    return !inside;
  });
  return inside;
}

void main() {
  late _Folders source;
  late WorkspaceController work;

  Future<void> mount(
    WidgetTester tester, {
    double width = 1080,
    bool failure = false,
  }) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = Size(width, 720);
    source = _Folders()..fail = failure;
    work = WorkspaceController(project: 'desk', files: source);
    addTearDown(() {
      work.dispose();
      tester.view.resetDevicePixelRatio();
      tester.view.resetPhysicalSize();
    });
    await work.browse('src');
    await tester.pumpWidget(MaterialApp(home: IdeShell(controller: work)));
    await tester.pumpAndSettle();
    expect(source.listed, ['src']);
    expect(work.listFault, failure ? WorkspaceFault.listing : null);
  }

  Future<void> tap(WidgetTester tester, Finder target) async {
    expect(target.hitTestable(), findsOneWidget);
    await tester.tap(target);
    await tester.pumpAndSettle();
    expect(tester.takeException(), isNull);
  }

  Future<void> tabTo(WidgetTester tester, Finder target) async {
    for (var i = 0; i < 25 && !_inside(target); i++) {
      await tester.sendKeyEvent(LogicalKeyboardKey.tab);
      await tester.pumpAndSettle();
    }
    expect(_inside(target), isTrue);
  }

  void noDocuments(WidgetTester tester) {
    expect(work.tabs, isEmpty);
    expect(source.files.reads, 0);
    expect(source.files.writes, 0);
    expect(tester.takeException(), isNull);
  }

  for (final width in [320.0, 740.0, 1080.0]) {
    testWidgets(
      'fresh retry, refresh and up at $width list the correct directory once per tap',
      (tester) async {
        await mount(tester, width: width, failure: true);
        source.fail = false;
        await tap(tester, _retry);
        expect(source.listed, ['src', 'src']);
        expect(work.listFault, isNull);
        expect(find.text('main.dart'), findsOneWidget);
        await tap(tester, _refresh);
        expect(source.listed, ['src', 'src', 'src']);
        await tap(tester, _up);
        expect(source.listed, ['src', 'src', 'src', '']);
        expect(work.directory, '');
        expect(_up, findsNothing);
        noDocuments(tester);
      },
    );
  }

  for (final (name, target, key) in [
    ('up', _up, LogicalKeyboardKey.enter),
    ('refresh', _refresh, LogicalKeyboardKey.space),
    ('retry', _retry, LogicalKeyboardKey.numpadEnter),
  ]) {
    testWidgets(
      '$name from an old focus cannot redirect; fresh keyboard activation lists once',
      (tester) async {
        final retry = name == 'retry';
        await mount(tester, failure: retry);
        await tabTo(tester, target);
        await work.browse('next/leaf');
        expect(_inside(target), isTrue);
        await tester.sendKeyEvent(key);
        await tester.pumpAndSettle();
        expect(source.listed, ['src', 'next/leaf']);
        expect(work.directory, 'next/leaf');
        source.fail = false;
        await tabTo(tester, target);
        await tester.sendKeyEvent(key);
        await tester.pumpAndSettle();
        final destination = name == 'up' ? 'next' : 'next/leaf';
        expect(work.directory, destination);
        expect(source.listed, ['src', 'next/leaf', destination]);
        expect(work.listFault, isNull);
        noDocuments(tester);
      },
    );
  }

  testWidgets(
    'a retry held over another identical failure is retired; a fresh retry can recover',
    (tester) async {
      await mount(tester, failure: true);
      final point = tester.getCenter(_retry);
      final down = await tester.startGesture(point);
      await tester.pump(const Duration(milliseconds: 25));
      await work.refresh();
      await tester.pump();
      expect(tester.getRect(_retry).contains(point), isTrue);
      await down.up();
      await tester.pumpAndSettle();
      expect(source.listed, ['src', 'src']);
      expect(work.listFault, WorkspaceFault.listing);
      source.fail = false;
      await tap(tester, _retry);
      expect(source.listed, ['src', 'src', 'src']);
      expect(work.listFault, isNull);
      noDocuments(tester);
    },
  );

  testWidgets(
    'a fresh up may supersede a pending refresh; its late result cannot replace root',
    (tester) async {
      await mount(tester);
      final refresh = tester.widget<IconButton>(_refresh).onPressed!;
      final gate = source.gate = Completer<DirectorySnapshot>();
      await tester.tap(_refresh);
      await tester.pump();
      expect(work.loading, isTrue);
      expect(tester.widget<IconButton>(_refresh).onPressed, isNull);
      refresh();
      expect(source.listed, ['src', 'src']);
      source.gate = null;
      await tap(tester, _up);
      expect(source.listed, ['src', 'src', '']);
      expect(work.directory, '');
      final current = work.snapshot;
      gate.complete(DirectorySnapshot(const [WorkspaceEntry('late.txt')]));
      await tester.pumpAndSettle();
      expect(work.snapshot, same(current));
      expect(find.text('late.txt'), findsNothing);
      expect(work.loading, isFalse);
      noDocuments(tester);
    },
  );

  testWidgets(
    'a background edit does not retire a valid up action or change the draft',
    (tester) async {
      await mount(tester);
      await work.open('src/main.dart');
      final draft = work.current!;
      await tester.pumpAndSettle();
      final down = await tester.startGesture(tester.getCenter(_up));
      await tester.pump(const Duration(milliseconds: 25));
      draft.text.text = 'keep this draft';
      await tester.pump();
      await down.up();
      await tester.pumpAndSettle();
      expect(source.listed, ['src', '']);
      expect(work.current, same(draft));
      expect(draft.text.text, 'keep this draft');
      expect(draft.dirty, isTrue);
      expect(source.files.reads, 1);
      expect(source.files.writes, 0);
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets(
    'same project and path on another controller revoke all old callbacks together',
    (tester) async {
      await mount(tester, failure: true);
      final previous = [
        tester.widget<IconButton>(_up).onPressed!,
        tester.widget<IconButton>(_refresh).onPressed!,
        tester.widget<TextButton>(_retry).onPressed!,
      ];
      final other = _Folders();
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
      for (final action in previous) {
        action();
      }
      await tester.pumpAndSettle();
      expect(source.listed, ['src']);
      expect(other.listed, ['src']);
      await tap(tester, _refresh);
      expect(source.listed, ['src']);
      expect(other.listed, ['src', 'src']);
      expect(other.files.reads, 0);
      expect(other.files.writes, 0);
      noDocuments(tester);
    },
  );
}

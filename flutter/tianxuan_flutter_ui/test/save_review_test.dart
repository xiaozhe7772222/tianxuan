import 'dart:async';

import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:tianxuan_flutter_ui/tianxuan_flutter_ui.dart';

import 'support/memory_files.dart';

Finder _key(String name) => find.byKey(ValueKey('ide.' + name));

void main() {
  late MemoryFiles files;
  late WorkspaceController work;
  late EditorBuffer original;
  late int exits;
  const draft = 'reviewed draft';
  const changed = 'new draft from host';

  Future<void> mount(WidgetTester tester) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(960, 600);
    files = MemoryFiles();
    work = WorkspaceController(project: 'same-name', files: files);
    exits = 0;
    addTearDown(() {
      work.dispose();
      tester.view.resetDevicePixelRatio();
      tester.view.resetPhysicalSize();
    });
    await work.open('a.txt');
    original = work.current!..text.text = draft;
    await tester.pumpWidget(
      MaterialApp(
        home: IdeShell(controller: work, onExit: () => exits++),
      ),
    );
    await tester.pumpAndSettle();
  }

  Future<void> ask(WidgetTester tester, {bool exit = false}) async {
    if (exit) {
      await tester.binding.handlePopRoute();
    } else {
      await tester.tap(_key('close'));
    }
    await tester.pumpAndSettle();
    expect(find.text('保存修改？'), findsOneWidget);
    expect(tester.takeException(), isNull);
  }

  Future<void> replace(WidgetTester tester) async {
    final otherFiles = MemoryFiles();
    final other = WorkspaceController(project: work.project, files: otherFiles);
    addTearDown(other.dispose);
    await other.open(original.path);
    other.current!.text.text = 'other workspace';
    await tester.pumpWidget(MaterialApp(home: IdeShell(controller: other)));
    await tester.pumpAndSettle();
    expect(tester.takeException(), isNull);
    expect(other.current!.text.text, 'other workspace');
    expect(otherFiles.writes, 0);
    expect(exits, 0);
  }

  Future<void> startSave(WidgetTester tester) async {
    files.writeGate = Completer<void>();
    await ask(tester, exit: true);
    await tester.tap(find.text('保存并关闭'));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 500));
    expect(work.writing, isTrue);
    expect(files.writes, 1);
    expect(exits, 0);
  }

  Future<void> committed(WidgetTester tester) async {
    files.writeGate!.complete();
    await tester.pumpAndSettle();
    expect(tester.takeException(), isNull);
    expect(work.writing, isFalse);
    expect(files.writes, 1);
    expect(files.data[original.path], draft);
    expect(work.tabs, contains(original));
    expect(exits, 0);
  }

  void untouched(String text) {
    expect(find.text('保存修改？'), findsNothing);
    expect(work.current, same(original));
    expect(original.text.text, text);
    expect(original.dirty, isTrue);
    expect(files.data['a.txt'], 'alpha');
    expect(files.writes, 0);
    expect(exits, 0);
  }

  for (final decision in ['放弃修改', '保存并关闭']) {
    testWidgets(
      'UI-13: a stale $decision tap cannot affect newer input before repaint',
      (tester) async {
        await mount(tester);
        await ask(tester, exit: true);
        // Model an asynchronous host edit between the last paint and a tap.
        original.text.text = changed;
        await tester.tap(find.text(decision));
        await tester.pumpAndSettle();
        expect(tester.takeException(), isNull);
        untouched(changed);
      },
    );
  }

  testWidgets(
    'a changed then restored string still revokes the original review',
    (tester) async {
      await mount(tester);
      await ask(tester);
      original.text.text = changed;
      original.text.text = draft;
      await tester.tap(find.text('放弃修改'));
      await tester.pumpAndSettle();
      expect(tester.takeException(), isNull);
      untouched(draft);
    },
  );

  testWidgets(
    'host edits stay visible and can be saved after fresh confirmation',
    (tester) async {
      await mount(tester);
      await ask(tester);
      original.text.text = changed;
      await tester.pumpAndSettle();
      untouched(changed);
      await ask(tester);
      await tester.tap(find.text('保存并关闭'));
      await tester.pumpAndSettle();
      expect(work.tabs, isEmpty);
      expect(files.data['a.txt'], changed);
      expect(files.writes, 1);
      expect(exits, 0);
    },
  );

  testWidgets(
    'same-name replacement before first dialog frame retires the old route',
    (tester) async {
      await mount(tester);
      await tester.tap(_key('close'));
      await replace(tester);
      untouched(draft);
    },
  );

  testWidgets('replacement retires only the old review under a newer overlay', (
    tester,
  ) async {
    await mount(tester);
    await ask(tester);
    final overlay = showDialog<void>(
      context: tester.element(find.text('保存修改？')),
      builder: (_) => const Dialog(child: Text('new overlay')),
    );
    await tester.pumpAndSettle();
    await replace(tester);
    expect(find.text('new overlay'), findsOneWidget);
    expect(find.text('保存修改？', skipOffstage: false), findsNothing);
    await tester.binding.handlePopRoute();
    await tester.pumpAndSettle();
    await overlay;
    untouched(draft);
  });

  testWidgets(
    'a new buffer at the same relative path is not the reviewed buffer',
    (tester) async {
      await mount(tester);
      await ask(tester);
      expect(work.close(original, discard: true), isTrue);
      await work.open('a.txt');
      final replacement = work.current!..text.text = draft;
      await tester.pumpAndSettle();
      expect(tester.takeException(), isNull);
      expect(find.text('保存修改？'), findsNothing);
      expect(work.current, same(replacement));
      expect(replacement, isNot(same(original)));
      expect(replacement.dirty, isTrue);
      expect(files.writes, 0);
    },
  );

  testWidgets('independent host save invalidates the old saved baseline', (
    tester,
  ) async {
    await mount(tester);
    await ask(tester);
    expect(await work.save(original), isTrue);
    original.text.text = changed;
    await tester.pumpAndSettle();
    expect(find.text('保存修改？'), findsNothing);
    expect(original.savedText, draft);
    expect(original.text.text, changed);
    expect(work.hasUnsaved, isTrue);
    expect(files.writes, 1);
  });

  testWidgets(
    'caret, style and directory notifications do not invalidate a review',
    (tester) async {
      await mount(tester);
      await ask(tester);
      original.text.selection = const TextSelection.collapsed(offset: 3);
      work.setEditorFont(original, 20);
      work.toggleEditorWrap(original);
      await work.refresh();
      await tester.pumpAndSettle();
      expect(find.text('保存修改？'), findsOneWidget);
      await tester.tap(find.text('保存并关闭'));
      await tester.pumpAndSettle();
      expect(work.tabs, isEmpty);
      expect(files.writes, 1);
      expect(files.data['a.txt'], draft);
      expect(exits, 0);
    },
  );

  testWidgets('a second revision during write prevents close even after undo', (
    tester,
  ) async {
    await mount(tester);
    await startSave(tester);
    original.text.text = changed;
    original.text.text = draft;
    await committed(tester);
    expect(work.current, same(original));
    expect(original.savedText, draft);
    expect(original.text.text, draft);
    expect(original.dirty, isFalse);
  });

  testWidgets('changing active tab during write no longer closes or exits', (
    tester,
  ) async {
    await mount(tester);
    await work.open('b.txt');
    final other = work.current!;
    work.select(original);
    await tester.pumpAndSettle();
    await startSave(tester);
    work.select(other);
    await committed(tester);
    expect(work.current, same(other));
    expect(other.text.text, 'beta');
    expect(original.dirty, isFalse);
  });

  testWidgets(
    'a newer draft during write does not alter the accepted snapshot',
    (tester) async {
      await mount(tester);
      await startSave(tester);
      original.text.text = changed;
      await committed(tester);
      expect(work.current, same(original));
      expect(original.text.text, changed);
      expect(original.savedText, draft);
      expect(original.dirty, isTrue);
    },
  );

  testWidgets(
    'replacement during write does not redirect or undo a committed save',
    (tester) async {
      await mount(tester);
      await startSave(tester);
      await replace(tester);
      await committed(tester);
      expect(original.dirty, isFalse);
    },
  );
}

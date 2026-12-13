import 'dart:async';

import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:tianxuan_flutter_ui/tianxuan_flutter_ui.dart';

import 'support/memory_files.dart';

Finder _key(String name) => find.byKey(ValueKey('ide.' + name));

class _OnPop extends NavigatorObserver {
  VoidCallback? intercept;
  @override
  void didPop(Route<dynamic> route, Route<dynamic>? previousRoute) {
    super.didPop(route, previousRoute);
    final callback = intercept;
    intercept = null;
    callback?.call();
  }
}

void main() {
  const draft = 'new draft';
  const later = 'next edit';
  late WorkspaceController work;
  late EditorBuffer original;
  late MemoryFiles files;
  late _OnPop observer;
  late int exits;

  Future<void> mount(WidgetTester tester, {double width = 960}) async {
    files = MemoryFiles();
    work = WorkspaceController(project: 'same', files: files);
    observer = _OnPop();
    exits = 0;
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = Size(width, 640);
    addTearDown(() {
      work.dispose();
      tester.view.resetDevicePixelRatio();
      tester.view.resetPhysicalSize();
    });
    await work.open('a.txt');
    original = work.current!..text.text = draft;
    await tester.pumpWidget(
      MaterialApp(
        navigatorObservers: [observer],
        home: IdeShell(controller: work, onExit: () => exits++),
      ),
    );
    await tester.pumpAndSettle();
  }

  Future<void> ask(WidgetTester tester) async {
    await tester.tap(_key('restore'));
    await tester.pumpAndSettle();
    expect(_key('restore.confirm').hitTestable(), findsOneWidget);
    expect(work.current, same(original));
    expect(tester.takeException(), isNull);
  }

  Future<void> confirm(WidgetTester tester) async {
    await tester.tap(_key('restore.confirm'));
    await tester.pumpAndSettle();
    expect(tester.takeException(), isNull);
    expect(_key('restore.confirm'), findsNothing);
  }

  void unchanged({String text = draft}) {
    expect(work.current, same(original));
    expect(original.text.text, text);
    expect(original.dirty, isTrue);
    expect(original.savedText, 'alpha');
    expect(files.data[original.path], 'alpha');
    expect(files.writes, 0);
    expect(exits, 0);
    expect(_key('restore.confirm'), findsNothing);
  }

  for (final undo in [false, true]) {
    testWidgets(
      'a changed body invalidates the painted decision even after undo: $undo',
      (tester) async {
        await mount(tester);
        await ask(tester);
        original.text.text = later;
        if (undo) original.text.text = draft;
        // Tap the old, still-painted action before the cancellation frame.
        await confirm(tester);
        unchanged(text: undo ? draft : later);
        await ask(tester);
        await confirm(tester);
        expect(original.text.text, 'alpha');
        expect(work.current, same(original));
        expect(files.writes, 0);
      },
    );
  }

  testWidgets('an edit during Navigator.pop still beats the earlier decision', (
    tester,
  ) async {
    await mount(tester);
    await ask(tester);
    observer.intercept = () => original.text.text = later;
    await confirm(tester);
    expect(observer.intercept, isNull);
    unchanged(text: later);
  });

  testWidgets(
    'switching to another dirty tab and back revokes the confirmation',
    (tester) async {
      await mount(tester);
      await work.open('b.txt');
      final other = work.current!..text.text = 'other draft';
      work.select(original);
      await tester.pumpAndSettle();
      await ask(tester);
      work.select(other);
      work.select(original);
      await confirm(tester);
      unchanged();
      expect(other.text.text, 'other draft');
      expect(other.dirty, isTrue);
    },
  );

  testWidgets(
    'closing then reopening at the same path cannot affect the replacement',
    (tester) async {
      await mount(tester);
      await ask(tester);
      expect(work.close(original, discard: true), isTrue);
      await work.open('a.txt');
      final replacement = work.current!..text.text = draft;
      await confirm(tester);
      expect(work.current, same(replacement));
      expect(replacement, isNot(same(original)));
      expect(replacement.text.text, draft);
      expect(replacement.dirty, isTrue);
      expect(files.reads, 2);
      expect(files.writes, 0);
      expect(exits, 0);
    },
  );

  testWidgets(
    'same project name on a different controller retires only its predecessor dialog',
    (tester) async {
      await mount(tester);
      await ask(tester);
      final modal = showDialog<void>(
        context: tester.element(_key('restore.confirm')),
        builder: (_) => const Dialog(child: Text('newer overlay')),
      );
      await tester.pumpAndSettle();
      final otherFiles = MemoryFiles();
      final replacement = WorkspaceController(
        project: work.project,
        files: otherFiles,
      );
      addTearDown(replacement.dispose);
      await replacement.open('a.txt');
      replacement.current!.text.text = draft;
      await tester.pumpWidget(
        MaterialApp(
          navigatorObservers: [observer],
          home: IdeShell(controller: replacement),
        ),
      );
      await tester.pumpAndSettle();
      expect(find.text('放弃修改？', skipOffstage: false), findsNothing);
      expect(find.text('newer overlay'), findsOneWidget);
      await tester.binding.handlePopRoute();
      await tester.pumpAndSettle();
      await modal;
      unchanged();
      expect(replacement.current!.text.text, draft);
      expect(otherFiles.writes, 0);
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets(
    'a write that starts during review revokes it; further edits survive the commit',
    (tester) async {
      await mount(tester);
      await ask(tester);
      files.writeGate = Completer<void>();
      final saving = work.save(original);
      expect(original.saving, isTrue);
      await tester.tap(_key('restore.confirm'));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 400));
      expect(tester.widget<IconButton>(_key('restore')).onPressed, isNull);
      expect(original.text.text, draft);
      original.text.text = later;
      files.writeGate!.complete();
      expect(await saving, isFalse);
      await tester.pumpAndSettle();
      expect(_key('restore.confirm'), findsNothing);
      expect(work.current, same(original));
      expect(original.text.text, later);
      expect(original.savedText, draft);
      expect(original.dirty, isTrue);
      expect(files.writes, 1);
      expect(exits, 0);
      await ask(tester);
      await confirm(tester);
      expect(original.text.text, draft);
      expect(files.writes, 1);
    },
  );

  testWidgets(
    'even a failed independent save permanently revokes its previous restore dialog',
    (tester) async {
      await mount(tester);
      await ask(tester);
      files.nextFault = WorkspaceFault.denied;
      expect(await work.save(original), isFalse);
      await confirm(tester);
      expect(original.text.text, draft);
      expect(original.dirty, isTrue);
      expect(original.fault, WorkspaceFault.denied);
      expect(work.current, same(original));
      expect(files.writes, 1);
      expect(exits, 0);
    },
  );

  testWidgets(
    'composition disables restore and cancels an open review without committing',
    (tester) async {
      await mount(tester);
      await ask(tester);
      final composing = original.text.value.copyWith(
        selection: const TextSelection.collapsed(offset: 3),
        composing: const TextRange(start: 0, end: 3),
      );
      original.text.value = composing;
      await confirm(tester);
      unchanged();
      expect(original.text.value, composing);
      expect(tester.widget<IconButton>(_key('restore')).onPressed, isNull);
      original.text.clearComposing();
      await tester.pumpAndSettle();
      expect(tester.widget<IconButton>(_key('restore')).onPressed, isNotNull);
      await ask(tester);
      await confirm(tester);
      expect(original.text.text, 'alpha');
    },
  );

  testWidgets(
    'selection, layout and directory refresh do not replace the reviewed document',
    (tester) async {
      await mount(tester);
      await ask(tester);
      original.text.selection = const TextSelection.collapsed(offset: 1);
      work.toggleEditorWrap(original);
      work.setEditorFont(original, 24);
      await work.refresh();
      await tester.pumpAndSettle();
      await confirm(tester);
      expect(original.text.text, 'alpha');
      expect(original.text.selection.extentOffset, 5);
      expect(original.wrap, isTrue);
      expect(original.font, 24);
      expect(files.reads, 1);
      expect(files.writes, 0);
      expect(work.current, same(original));
    },
  );

  testWidgets('an old narrow menu cannot restore a newer active tab', (
    tester,
  ) async {
    await mount(tester, width: 479);
    expect(_key('restore'), findsNothing);
    await tester.tap(_key('options'));
    await tester.pumpAndSettle();
    expect(_key('restore').hitTestable(), findsOneWidget);
    final stale = tester.widget<PopupMenuItem<void>>(_key('restore')).onTap!;
    await work.open('b.txt');
    final other = work.current!..text.text = later;
    await tester.pumpAndSettle();
    expect(_key('restore'), findsNothing);
    // A callback captured before the stale menu disappeared is also inert.
    stale();
    await tester.pumpAndSettle();
    expect(_key('restore.confirm'), findsNothing);
    expect(original.text.text, draft);
    expect(other.text.text, later);
    expect(work.current, same(other));
    expect(files.writes, 0);
    expect(exits, 0);
    expect(tester.takeException(), isNull);
  });

  testWidgets(
    'a pending compact menu choice cannot run against a save in flight',
    (tester) async {
      await mount(tester, width: 320);
      await tester.tap(_key('options'));
      await tester.pumpAndSettle();
      files.writeGate = Completer<void>();
      final saving = work.save(original);
      await tester.tap(_key('restore'));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 400));
      expect(_key('restore.confirm'), findsNothing);
      expect(original.text.text, draft);
      expect(work.writing, isTrue);
      files.writeGate!.complete();
      expect(await saving, isTrue);
      await tester.pumpAndSettle();
      expect(original.savedText, draft);
      expect(original.text.text, draft);
      expect(work.current, same(original));
      expect(files.writes, 1);
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets(
    'a clean tab has no action and restoring never consumes the next close decision',
    (tester) async {
      await mount(tester, width: 480);
      expect(_key('restore').hitTestable(), findsOneWidget);
      await ask(tester);
      await confirm(tester);
      expect(_key('restore'), findsNothing);
      await tester.tap(_key('options'));
      await tester.pumpAndSettle();
      expect(_key('restore'), findsNothing);
      await tester.binding.handlePopRoute();
      await tester.pumpAndSettle();
      original.text.text = later;
      await tester.pumpAndSettle();
      await tester.tap(_key('close'));
      await tester.pumpAndSettle();
      expect(find.text('保存修改？'), findsOneWidget);
      expect(_key('restore.confirm'), findsNothing);
      await tester.tap(find.text('放弃修改'));
      await tester.pumpAndSettle();
      expect(work.tabs, isEmpty);
      expect(files.writes, 0);
      expect(exits, 0);
    },
  );
}

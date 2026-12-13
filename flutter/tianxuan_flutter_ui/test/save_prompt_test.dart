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
  const draft = TextEditingValue(
    text: 'unsaved',
    selection: TextSelection(baseOffset: 1, extentOffset: 4),
  );

  Future<void> mount(
    WidgetTester tester,
    double width, {
    String path = 'a.txt',
    double height = 400,
    double inset = 304,
    double scale = 1,
  }) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = Size(width, height);
    tester.view.viewInsets = FakeViewPadding(bottom: inset);
    tester.platformDispatcher.textScaleFactorTestValue = scale;
    exits = 0;
    files = MemoryFiles();
    files.data[path] = 'alpha';
    work = WorkspaceController(project: 'layout', files: files);
    addTearDown(() {
      work.dispose();
      tester.view.resetDevicePixelRatio();
      tester.view.resetPhysicalSize();
      tester.view.resetViewInsets();
      tester.platformDispatcher.clearTextScaleFactorTestValue();
    });
    await work.open(path);
    original = work.current!;
    original.text.value = draft;
    await tester.pumpWidget(
      MaterialApp(
        home: IdeShell(controller: work, onExit: () => exits++),
      ),
    );
    await tester.pumpAndSettle();
    expect(tester.takeException(), isNull);
  }

  Future<void> prompt(WidgetTester tester, {bool system = false}) async {
    if (system) {
      await tester.binding.handlePopRoute();
    } else {
      await tester.tap(_key('close'));
    }
    await tester.pumpAndSettle();
    expect(tester.takeException(), isNull);
    expect(find.text('保存修改？').hitTestable(), findsOneWidget);
    expect(find.text('继续编辑').hitTestable(), findsOneWidget);
    expect(exits, 0);
  }

  Future<void> choose(
    WidgetTester tester,
    String label, {
    bool pending = false,
  }) async {
    final target = find.text(label);
    await tester.ensureVisible(target);
    await tester.pumpAndSettle();
    expect(target.hitTestable(), findsOneWidget);
    await tester.tap(target);
    if (pending) {
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 500));
    } else {
      await tester.pumpAndSettle();
    }
    expect(tester.takeException(), isNull);
  }

  void preserved() {
    expect(work.current, same(original));
    expect(original.text.value, draft);
    expect(original.dirty, isTrue);
    expect(files.data[original.path], 'alpha');
    expect(files.writes, 0);
    expect(exits, 0);
  }

  for (final width in [320, 840, 960]) {
    testWidgets(
      'UI-12: continue in 96dp without summoning an idle input at $width',
      (tester) async {
        await mount(tester, width.toDouble());
        await prompt(tester);
        await choose(tester, '继续编辑');
        expect(tester.testTextInput.isVisible, isFalse);
        preserved();
      },
    );
  }

  testWidgets(
    'continue across a fold and keyboard resize returns to a live selection',
    (tester) async {
      await mount(tester, 1280, height: 720, inset: 0);
      await tester.showKeyboard(_key('text'));
      original.text.value = draft;
      await tester.pumpAndSettle();
      await prompt(tester, system: true);
      tester.view.physicalSize = const Size(320, 400);
      tester.platformDispatcher.textScaleFactorTestValue = 1.6;
      tester.view.viewInsets = const FakeViewPadding(bottom: 304);
      await tester.pumpAndSettle();
      expect(tester.takeException(), isNull);
      await choose(tester, '继续编辑');
      expect(
        tester.widget<TextField>(_key('text')).focusNode!.hasFocus,
        isTrue,
      );
      preserved();
      tester.view.viewInsets = const FakeViewPadding();
      tester.view.physicalSize = const Size(1280, 720);
      await tester.pumpAndSettle();
      expect(tester.takeException(), isNull);
      preserved();
    },
  );

  testWidgets(
    'explicit discard closes just this tab and does not write its sibling',
    (tester) async {
      await mount(tester, 840, scale: 1.6);
      await work.open('b.txt');
      final other = work.current!..text.text = 'second draft';
      work.select(original);
      await tester.pumpAndSettle();
      await prompt(tester);
      await choose(tester, '放弃修改');
      expect(work.tabs, [other]);
      expect(work.current, same(other));
      expect(other.text.text, 'second draft');
      expect(other.dirty, isTrue);
      expect(files.data['a.txt'], 'alpha');
      expect(files.data['b.txt'], 'beta');
      expect(files.writes, 0);
      expect(exits, 0);
    },
  );

  testWidgets(
    'long path and actions scroll as one in a short physical window',
    (tester) async {
      final path = 'folder/' * 7 + 'note.txt';
      await mount(tester, 320, path: path, height: 100, inset: 0, scale: 1.6);
      await prompt(tester);
      expect(find.text(path), findsOneWidget);
      expect(find.text('保存并关闭').hitTestable(), findsNothing);
      await tester.drag(find.text('保存修改？'), const Offset(0, -500));
      await tester.pumpAndSettle();
      expect(find.text('保存并关闭').hitTestable(), findsOneWidget);
      await tester.tap(find.text('保存并关闭'));
      await tester.pumpAndSettle();
      expect(tester.takeException(), isNull);
      expect(work.tabs, isEmpty);
      expect(work.hasUnsaved, isFalse);
      expect(files.data[path], draft.text);
      expect(files.writes, 1);
      expect(exits, 0);
    },
  );

  testWidgets(
    'a failed short-window save preserves both the external version and the draft',
    (tester) async {
      await mount(tester, 960);
      files.data['a.txt'] = 'external';
      await prompt(tester);
      await choose(tester, '保存并关闭');
      expect(work.current, same(original));
      expect(original.dirty, isTrue);
      expect(original.text.value, draft);
      expect(original.fault, WorkspaceFault.conflict);
      expect(files.data['a.txt'], 'external');
      expect(files.writes, 1);
      expect(exits, 0);
    },
  );

  testWidgets(
    'newer input while saving survives system Back in a short window',
    (tester) async {
      await mount(tester, 320, scale: 1.6);
      files.writeGate = Completer<void>();
      await prompt(tester, system: true);
      await choose(tester, '保存并关闭', pending: true);
      expect(work.writing, isTrue);
      expect(exits, 0);
      await tester.enterText(_key('text'), 'newer draft');
      files.writeGate!.complete();
      await tester.pumpAndSettle();
      expect(tester.takeException(), isNull);
      expect(files.data['a.txt'], draft.text);
      expect(original.text.text, 'newer draft');
      expect(work.current, same(original));
      expect(work.hasUnsaved, isTrue);
      expect(exits, 0);
      await prompt(tester, system: true);
      await choose(tester, '保存并关闭');
      expect(work.tabs, isEmpty);
      expect(files.data['a.txt'], 'newer draft');
      expect(files.writes, 2);
      expect(exits, 1);
    },
  );

  testWidgets('Back dismisses the decision instead of discarding a draft', (
    tester,
  ) async {
    await mount(tester, 320, height: 100, inset: 0);
    await prompt(tester);
    await tester.binding.handlePopRoute();
    await tester.pumpAndSettle();
    expect(tester.takeException(), isNull);
    expect(find.text('保存修改？'), findsNothing);
    preserved();
  });

  testWidgets(
    'system Back handles two drafts separately without implicit discard',
    (tester) async {
      await mount(tester, 960);
      await work.open('b.txt');
      final other = work.current!..text.text = 'second draft';
      await tester.pumpAndSettle();
      await prompt(tester, system: true);
      expect(find.text('a.txt'), findsWidgets);
      await choose(tester, '保存并关闭');
      expect(find.text('保存修改？'), findsOneWidget);
      expect(work.current, same(other));
      await choose(tester, '继续编辑');
      expect(work.tabs, [other]);
      expect(files.data['a.txt'], draft.text);
      expect(files.data['b.txt'], 'beta');
      expect(other.text.text, 'second draft');
      expect(other.dirty, isTrue);
      expect(files.writes, 1);
      expect(exits, 0);
    },
  );
}

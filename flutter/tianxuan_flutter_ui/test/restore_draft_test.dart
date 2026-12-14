import 'dart:async';

import 'package:flutter/services.dart' show LogicalKeyboardKey;
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:tianxuan_flutter_ui/tianxuan_flutter_ui.dart';

import 'support/memory_files.dart';

Finder _key(String name) => find.byKey(ValueKey('ide.' + name));

void main() {
  const draft = TextEditingValue(
    text: 'if new(42)\n🧩',
    selection: TextSelection(baseOffset: 6, extentOffset: 1),
  );
  late MemoryFiles files;
  late WorkspaceController work;
  late EditorBuffer original;
  late int exits;

  Future<void> mount(
    WidgetTester tester, {
    String path = 'a.txt',
    String baseline = 'fun one()\r\n🧩\n',
    double width = 1280,
    double height = 640,
    double inset = 0,
    double scale = 1,
  }) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = Size(width, height);
    tester.view.viewInsets = FakeViewPadding(bottom: inset);
    tester.platformDispatcher.textScaleFactorTestValue = scale;
    files = MemoryFiles()..data[path] = baseline;
    work = WorkspaceController(project: 'restore-project', files: files);
    exits = 0;
    addTearDown(() {
      work.dispose();
      tester.view.resetDevicePixelRatio();
      tester.view.resetPhysicalSize();
      tester.view.resetViewInsets();
      tester.platformDispatcher.clearTextScaleFactorTestValue();
    });
    await work.open(path);
    original = work.current!..text.value = draft;
    await tester.pumpWidget(
      MaterialApp(
        home: IdeShell(controller: work, onExit: () => exits++),
      ),
    );
    await tester.pumpAndSettle();
    expect(tester.takeException(), isNull);
  }

  Future<void> tap(WidgetTester tester, Finder target) async {
    expect(target, findsOneWidget);
    await tester.ensureVisible(target);
    await tester.pumpAndSettle();
    expect(target.hitTestable(), findsOneWidget);
    await tester.tap(target);
    await tester.pumpAndSettle();
    expect(tester.takeException(), isNull);
  }

  Future<void> ask(WidgetTester tester, {bool menu = false}) async {
    final before = original.text.value;
    if (menu) await tap(tester, _key('options'));
    await tap(tester, _key('restore'));
    expect(find.text('放弃修改？'), findsOneWidget);
    expect(find.text('保存并关闭'), findsNothing);
    expect(
      find.descendant(
        of: _key('restore.scroll'),
        matching: find.text(original.path),
      ),
      findsOneWidget,
    );
    expect(original.text.value, before);
    expect(original.dirty, isTrue);
    expect(exits, 0);
  }

  Future<void> confirm(WidgetTester tester) async {
    await tap(tester, _key('restore.confirm'));
    expect(find.text('放弃修改？'), findsNothing);
    expect(work.current, same(original));
    expect(original.dirty, isFalse);
    expect(original.text.text, original.savedText);
    expect(
      original.text.selection,
      TextSelection.collapsed(offset: original.savedText!.length),
    );
    expect(original.text.value.composing, TextRange.empty);
    expect(_key('restore'), findsNothing);
    expect(exits, 0);
  }

  testWidgets(
    'confirmed restore changes only this control and never re-reads a changed file',
    (tester) async {
      await mount(tester);
      final controller = original.text;
      final baseline = original.savedText;
      work.toggleEditorWrap(original);
      work.setEditorFont(original, 21);
      await work.open('b.txt');
      final other = work.current!..text.text = 'unsaved sibling';
      work.select(original);
      await tester.pumpAndSettle();
      files.data[original.path] = 'external change';
      await ask(tester);
      expect(files.writes, 0);
      await confirm(tester);
      expect(work.tabs, [original, other]);
      expect(work.hasUnsaved, isTrue);
      expect(original.text, same(controller));
      expect(original.text.text, baseline);
      expect(original.wrap, isTrue);
      expect(original.font, 21);
      expect(other.dirty, isTrue);
      expect(other.text.text, 'unsaved sibling');
      expect(files.reads, 2);
      expect(files.writes, 0);
      expect(files.data[original.path], 'external change');
      expect(find.text('3 行  14 字符'), findsOneWidget);
    },
  );

  for (final dismissal in ['继续编辑', 'back', 'escape']) {
    testWidgets(
      'cancel via $dismissal preserves the original reversed selection and idle keyboard',
      (tester) async {
        await mount(tester);
        await ask(tester);
        switch (dismissal) {
          case 'back':
            await tester.binding.handlePopRoute();
          case 'escape':
            await tester.sendKeyEvent(LogicalKeyboardKey.escape);
          default:
            await tap(tester, find.text('继续编辑'));
        }
        await tester.pumpAndSettle();
        expect(tester.takeException(), isNull);
        expect(find.text('放弃修改？'), findsNothing);
        expect(original.text.value, draft);
        expect(work.current, same(original));
        expect(original.dirty, isTrue);
        expect(tester.testTextInput.isVisible, isFalse);
        expect(files.reads, 1);
        expect(files.writes, 0);
        expect(exits, 0);
      },
    );
  }

  testWidgets(
    'long path, large text and 96 dp after insets keep both confirmation actions reachable',
    (tester) async {
      await mount(
        tester,
        path: 'folder/' * 8 + 'target.kt',
        width: 320,
        height: 400,
        inset: 304,
        scale: 1.6,
      );
      expect(_key('restore'), findsNothing);
      await ask(tester, menu: true);
      await tap(tester, find.text('继续编辑'));
      expect(original.text.value, draft);
      expect(tester.testTextInput.isVisible, isFalse);
      await ask(tester, menu: true);
      await confirm(tester);
      expect(files.writes, 0);
      expect(files.reads, 1);
      expect(original.text.text, 'fun one()\r\n🧩\n');
      expect(tester.testTextInput.isVisible, isFalse);
    },
  );

  testWidgets(
    'empty baseline is valid; a later restore uses the last successful save',
    (tester) async {
      await mount(tester, baseline: '');
      await ask(tester);
      await confirm(tester);
      expect(original.text.text, isEmpty);
      expect(original.text.selection.extentOffset, 0);
      original.text.text = 'saved🧩\r\n';
      expect(await work.save(original), isTrue);
      original.text.clear();
      await tester.pumpAndSettle();
      await ask(tester);
      await confirm(tester);
      expect(original.text.text, 'saved🧩\r\n');
      expect(files.reads, 1);
      expect(files.writes, 1);
    },
  );

  testWidgets(
    'late successful save updates the baseline, not the newer draft until fresh confirmation',
    (tester) async {
      await mount(tester);
      files.writeGate = Completer<void>();
      final saving = work.save(original);
      original.text.text = 'newer during save';
      files.writeGate!.complete();
      expect(await saving, isFalse);
      await tester.pumpAndSettle();
      expect(original.text.text, 'newer during save');
      expect(original.savedText, draft.text);
      await ask(tester);
      await confirm(tester);
      expect(original.text.text, draft.text);
      expect(files.data[original.path], draft.text);
      expect(files.writes, 1);
      expect(files.reads, 1);
    },
  );

  testWidgets(
    'a failed save cannot promote the unsaved draft or erase conflict evidence',
    (tester) async {
      await mount(tester);
      final baseline = original.savedText;
      files.data[original.path] = 'external';
      expect(await work.save(original), isFalse);
      await tester.pumpAndSettle();
      expect(original.fault, WorkspaceFault.conflict);
      await ask(tester);
      await confirm(tester);
      expect(original.fault, WorkspaceFault.conflict);
      expect(original.text.text, baseline);
      expect(files.data[original.path], 'external');
      expect(files.writes, 1);
      expect(files.reads, 1);
    },
  );

  testWidgets(
    'restoring while resizing keeps the active editor and can be edited again',
    (tester) async {
      await mount(tester);
      await tester.showKeyboard(_key('text'));
      original.text.value = draft;
      final state = tester.state<EditableTextState>(find.byType(EditableText));
      await ask(tester);
      tester.view.physicalSize = const Size(320, 400);
      tester.view.viewInsets = const FakeViewPadding(bottom: 304);
      await tester.pumpAndSettle();
      await confirm(tester);
      expect(
        tester.state<EditableTextState>(find.byType(EditableText)),
        same(state),
      );
      expect(state.widget.focusNode.hasFocus, isTrue);
      await tester.enterText(_key('text'), 'next draft');
      await tester.pumpAndSettle();
      expect(original.dirty, isTrue);
      expect(original.text.text, 'next draft');
      expect(files.writes, 0);
      expect(exits, 0);
    },
  );
}

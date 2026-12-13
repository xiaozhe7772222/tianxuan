import 'dart:async';

import 'package:flutter/services.dart' show LogicalKeyboardKey, SystemChannels;
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:tianxuan_flutter_ui/tianxuan_flutter_ui.dart';

import 'support/memory_files.dart';

Finder _key(String name) => find.byKey(ValueKey('ide.' + name));

void main() {
  late MemoryFiles files;
  late WorkspaceController work;
  late EditorBuffer a;
  late EditorBuffer b;
  late List<Object?> copied;
  const submitted = '提交 A\r\n🧩\n';
  const later = 'more edits on A';
  const other = 'current draft B';

  Future<void> mount(WidgetTester tester, {double width = 960}) async {
    final messenger = tester.binding.defaultBinaryMessenger;
    copied = [];
    // Do not forward any call, including clipboard reads, to the platform.
    messenger.setMockMethodCallHandler(SystemChannels.platform, (call) async {
      if (call.method == 'Clipboard.setData') copied.add(call.arguments);
      return null;
    });
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = Size(width, 720);
    files = MemoryFiles();
    work = WorkspaceController(project: 'desk', files: files);
    addTearDown(() {
      messenger.setMockMethodCallHandler(SystemChannels.platform, null);
      work.dispose();
      tester.view.resetDevicePixelRatio();
      tester.view.resetPhysicalSize();
    });
    await work.open('a.txt');
    a = work.current!..text.text = submitted;
    await work.open('b.txt');
    b = work.current!..text.text = other;
    work.select(a);
    await tester.pumpWidget(MaterialApp(home: IdeShell(controller: work)));
    await tester.pumpAndSettle();
  }

  Future<void> tap(WidgetTester tester, Finder target) async {
    expect(target.hitTestable(), findsOneWidget);
    await tester.tap(target);
    await tester.pumpAndSettle();
    expect(tester.takeException(), isNull);
  }

  Future<void> shortcut(
    WidgetTester tester,
    LogicalKeyboardKey modifier,
    LogicalKeyboardKey letter,
  ) async {
    await tester.sendKeyDownEvent(modifier);
    await tester.sendKeyEvent(letter);
    await tester.sendKeyUpEvent(modifier);
    await tester.pumpAndSettle();
    expect(tester.takeException(), isNull);
  }

  void expectLiveB() {
    expect(work.current, same(b));
    expect(b.text.text, other);
    expect(b.savedText, 'beta');
    expect(b.dirty, isTrue);
    expect(files.data['b.txt'], 'beta');
  }

  for (final (name, key) in [
    ('Ctrl', LogicalKeyboardKey.controlLeft),
    ('Cmd', LogicalKeyboardKey.metaLeft),
  ]) {
    testWidgets(
      '$name+S saves latest input without waiting for a dirty or layout frame',
      (tester) async {
        await mount(tester, width: 320);
        work.select(b);
        b.text.text = 'beta';
        await tester.pumpAndSettle();
        await tester.showKeyboard(_key('text'));
        await tester.pumpAndSettle();
        expect(b.dirty, isFalse);
        tester.testTextInput.enterText('edited during this frame');
        await shortcut(tester, key, LogicalKeyboardKey.keyS);
        expect(files.writes, 1);
        expect(files.data['b.txt'], 'edited during this frame');
        expect(b.savedText, b.text.text);
        expect(b.dirty, isFalse);
        expect(a.dirty, isTrue);
        expect(files.data['a.txt'], 'alpha');
        expect(copied, isEmpty);
      },
    );
  }

  testWidgets(
    'a fresh toolbar after A to B to A copies the full current text and saves only A',
    (tester) async {
      await mount(tester);
      final old = tester.widget<IconButton>(_key('save')).onPressed!;
      work.select(b);
      work.select(a);
      await tester.pumpAndSettle();
      old();
      expect(files.writes, 0);
      await tap(tester, find.byTooltip('复制全文'));
      expect(copied, [
        {'text': submitted},
      ]);
      await tap(tester, _key('save'));
      expect(a.savedText, submitted);
      expect(a.dirty, isFalse);
      expect(files.writes, 1);
      expect(files.data['a.txt'], submitted);
      await tap(tester, _key('close'));
      expect(work.tabs, [b]);
      expectLiveB();
    },
  );

  testWidgets(
    'same active tab: refresh, cursor and width changes keep the ongoing press valid',
    (tester) async {
      await mount(tester);
      final gesture = await tester.startGesture(tester.getCenter(_key('save')));
      await tester.pump(const Duration(milliseconds: 25));
      a.text.value = const TextEditingValue(
        text: later,
        selection: TextSelection.collapsed(offset: 3),
      );
      work.select(a);
      await work.refresh();
      tester.view.physicalSize = const Size(962, 720);
      await tester.pump();
      await gesture.up();
      await tester.pumpAndSettle();
      expect(tester.takeException(), isNull);
      expect(files.writes, 1);
      expect(files.data['a.txt'], later);
      expect(a.text.selection.baseOffset, 3);
      expect(b.text.text, other);
      expect(copied, isEmpty);
    },
  );

  testWidgets(
    'normal keyboard find, gutter jump, options and restore still resolve on rendered B',
    (tester) async {
      await mount(tester);
      work.select(b);
      await tester.pumpAndSettle();
      await tester.showKeyboard(_key('text'));
      await shortcut(
        tester,
        LogicalKeyboardKey.controlLeft,
        LogicalKeyboardKey.keyF,
      );
      await tester.enterText(_key('inFile.query'), 'current');
      await tester.pumpAndSettle();
      await tap(tester, _key('inFile.close'));
      expect(b.text.selection.textInside(other), 'current');
      await tap(tester, _key('lines'));
      await tester.enterText(_key('line.input'), '1');
      await tester.pumpAndSettle();
      await tap(tester, _key('line.go'));
      expect(_key('line.input'), findsNothing);
      expect(b.text.selection, const TextSelection.collapsed(offset: 0));
      await tap(tester, _key('options'));
      await tap(tester, _key('wrap'));
      expect(b.wrap, isTrue);
      await tap(tester, _key('restore'));
      await tap(tester, _key('restore.confirm'));
      expect(b.text.text, 'beta');
      expect(b.dirty, isFalse);
      expect(a.text.text, submitted);
      expect(a.wrap, isFalse);
      expect(files.writes, 0);
      expect(copied, isEmpty);
    },
  );

  testWidgets('retry on the still-current failed tab reloads exactly once', (
    tester,
  ) async {
    await mount(tester);
    await work.open('new.txt');
    final failed = work.current!;
    await tester.pumpAndSettle();
    expect(failed.fault, WorkspaceFault.opening);
    files.data['new.txt'] = 'available now';
    final before = files.reads;
    await tap(tester, find.text('重试'));
    expect(files.reads, before + 1);
    expect(work.current, isNot(same(failed)));
    expect(work.current!.text.text, 'available now');
    expect(work.tabs.length, 3);
    expect(files.writes, 0);
    expect(copied, isEmpty);
  });

  for (final (name, fault) in [
    ('success', null),
    ('conflict', WorkspaceFault.conflict),
  ]) {
    testWidgets(
      'submitted A save $name after editing A and selecting B keeps both newer drafts',
      (tester) async {
        await mount(tester);
        final gate = files.writeGate = Completer<void>();
        files.nextFault = fault;
        final again = tester.widget<IconButton>(_key('save')).onPressed!;
        await tester.tap(_key('save'));
        expect(a.saving, isTrue);
        expect(files.writes, 1);
        again();
        expect(files.writes, 1);
        a.text.text = later;
        work.select(b);
        await tester.pump();
        expectLiveB();
        expect(work.close(a, discard: true), isFalse);
        gate.complete();
        await tester.pumpAndSettle();
        again();
        await tester.pumpAndSettle();
        expect(tester.takeException(), isNull);
        expect(a.saving, isFalse);
        expect(a.fault, fault);
        expect(a.savedText, fault == null ? submitted : 'alpha');
        expect(files.data['a.txt'], a.savedText);
        expect(a.text.text, later);
        expect(a.dirty, isTrue);
        expect(files.writes, 1);
        expect(work.tabs, [a, b]);
        expectLiveB();
        expect(copied, isEmpty);
      },
    );
  }

  testWidgets(
    'a submitted save continues after replacing the workbench with the same name',
    (tester) async {
      await mount(tester);
      final gate = files.writeGate = Completer<void>();
      final copy = tester
          .widget<IconButton>(
            find.widgetWithIcon(IconButton, Icons.copy_outlined),
          )
          .onPressed!;
      final close = tester.widget<IconButton>(_key('close')).onPressed!;
      final replacementFiles = MemoryFiles();
      final replacement = WorkspaceController(
        project: work.project,
        files: replacementFiles,
      );
      addTearDown(replacement.dispose);
      await replacement.open('a.txt');
      replacement.current!.text.text = 'separate draft';
      await tester.tap(_key('save'));
      expect(files.writes, 1);
      expect(a.saving, isTrue);
      await tester.pumpWidget(
        MaterialApp(home: IdeShell(controller: replacement)),
      );
      gate.complete();
      await tester.pumpAndSettle();
      expect(a.savedText, submitted);
      expect(a.dirty, isFalse);
      copy();
      close();
      await tester.pumpAndSettle();
      expect(work.tabs, [a, b]);
      expect(files.writes, 1);
      expect(files.data['a.txt'], submitted);
      expect(replacementFiles.writes, 0);
      expect(replacement.current!.text.text, 'separate draft');
      expect(copied, isEmpty);
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets(
    'old buttons cannot bypass an in-flight confirmed save or close the newer draft',
    (tester) async {
      await mount(tester);
      final gate = files.writeGate = Completer<void>();
      final save = tester.widget<IconButton>(_key('save')).onPressed!;
      final close = tester.widget<IconButton>(_key('close')).onPressed!;
      await tap(tester, _key('close'));
      await tester.tap(find.text('保存并关闭'));
      await tester.pump();
      expect(a.saving, isTrue);
      expect(files.writes, 1);
      a.text.text = later;
      work.select(b);
      gate.complete();
      await tester.pumpAndSettle();
      save();
      close();
      await tester.pumpAndSettle();
      expect(files.writes, 1);
      expect(files.data['a.txt'], submitted);
      expect(a.text.text, later);
      expect(a.dirty, isTrue);
      expect(work.tabs, [a, b]);
      expectLiveB();
      expect(find.text('保存并关闭'), findsNothing);
      expect(copied, isEmpty);
      expect(tester.takeException(), isNull);
    },
  );
}

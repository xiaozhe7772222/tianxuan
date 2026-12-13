import 'package:flutter/services.dart' show LogicalKeyboardKey;
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:tianxuan_flutter_ui/tianxuan_flutter_ui.dart';

import 'support/memory_files.dart';

Finder _key(String name) => find.byKey(ValueKey('ide.' + name));

class _Probe implements WorkspaceFiles {
  final store = MemoryFiles()..data['src/a.txt'] = 'not shown in src';
  final opened = <String>[];
  final listed = <String>[];

  @override
  Future<DirectorySnapshot> list(String project, String directory) {
    listed.add(directory);
    return store.list(project, directory);
  }

  @override
  Future<WorkspaceDocument> open(String project, String relativePath) {
    opened.add(relativePath);
    return store.open(project, relativePath);
  }
}

bool _focused(Finder target) {
  final focus = FocusManager.instance.primaryFocus?.context;
  if (focus == null || target.evaluate().isEmpty) return false;
  final root = target.evaluate().single;
  var found = identical(root, focus);
  focus.visitAncestorElements((ancestor) {
    found = found || identical(root, ancestor);
    return !found;
  });
  return found;
}

void main() {
  late _Probe files;
  late WorkspaceController work;

  Future<void> mount(WidgetTester tester, {double width = 1080}) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = Size(width, 720);
    files = _Probe();
    work = WorkspaceController(project: 'desk', files: files);
    addTearDown(() {
      work.dispose();
      tester.view.resetDevicePixelRatio();
      tester.view.resetPhysicalSize();
    });
    await tester.pumpWidget(MaterialApp(home: IdeShell(controller: work)));
    await tester.pumpAndSettle();
    expect(files.listed, ['']);
    expect(files.opened, isEmpty);
  }

  Future<void> tabTo(WidgetTester tester, String name) async {
    final target = _key(name);
    for (var i = 0; i < 25 && !_focused(target); i++) {
      await tester.sendKeyEvent(LogicalKeyboardKey.tab);
      await tester.pumpAndSettle();
    }
    expect(_focused(target), isTrue, reason: name);
  }

  Future<void> tap(WidgetTester tester, String name) async {
    final button = _key(name);
    expect(button.hitTestable(), findsOneWidget);
    await tester.tap(button);
    await tester.pumpAndSettle();
    expect(tester.takeException(), isNull);
  }

  void onlyMain(WidgetTester tester, {required bool keyboard}) {
    expect(files.listed, ['', 'src']);
    expect(files.opened, ['src/main.dart']);
    expect(work.tabs.single.path, 'src/main.dart');
    expect(work.current!.text.text, 'void main() {}');
    expect(
      tester.widget<TextField>(_key('text')).focusNode!.hasPrimaryFocus,
      keyboard,
    );
    expect(files.store.writes, 0);
    expect(tester.takeException(), isNull);
  }

  for (final (source, destination) in [
    ('openFirst', 'openFirst'),
    ('file.a.txt', 'file.src/main.dart'),
  ]) {
    for (final (name, key) in [
      ('Enter', LogicalKeyboardKey.enter),
      ('numpad Enter', LogicalKeyboardKey.numpadEnter),
      ('space', LogicalKeyboardKey.space),
    ]) {
      testWidgets(
        '$source: old $name reads nothing, fresh $name opens exactly the shown file',
        (tester) async {
          await mount(tester);
          await tabTo(tester, source);
          await work.browse('src');
          expect(_focused(_key(source)), isTrue);
          await tester.sendKeyEvent(key);
          await tester.pumpAndSettle();
          expect(files.listed, ['', 'src']);
          expect(files.opened, isEmpty);
          expect(work.tabs, isEmpty);
          expect(find.text('打开 main.dart'), findsOneWidget);
          await tabTo(tester, destination);
          await tester.sendKeyEvent(key);
          await tester.pumpAndSettle();
          onlyMain(tester, keyboard: true);
        },
      );
    }
  }

  for (final (width, control) in [
    (320.0, 'file.src/main.dart'),
    (740.0, 'file.src/main.dart'),
    (1080.0, 'openFirst'),
  ]) {
    testWidgets(
      'fresh touch at $width opens the displayed nested path once without keyboard focus',
      (tester) async {
        await mount(tester, width: width);
        await tap(tester, 'file.src');
        expect(files.opened, isEmpty);
        await tap(tester, control);
        onlyMain(tester, keyboard: false);
      },
    );
  }

  for (final name in ['file.a.txt', 'file.src', 'openFirst']) {
    testWidgets(
      '$name: a held press cannot transfer to a new listing with the same names',
      (tester) async {
        await mount(tester);
        final target = _key(name);
        expect(target.hitTestable(), findsOneWidget);
        final point = tester.getCenter(target);
        final press = await tester.startGesture(point);
        await tester.pump(const Duration(milliseconds: 25));
        await work.refresh();
        await tester.pump();
        expect(target, findsOneWidget);
        expect(tester.getRect(target).contains(point), isTrue);
        await press.up();
        await tester.pumpAndSettle();
        expect(files.opened, isEmpty);
        expect(files.listed, ['', '']);
        expect(files.store.writes, 0);
        expect(tester.takeException(), isNull);
        await tap(tester, name);
        if (name == 'file.src') {
          expect(files.listed, ['', '', 'src']);
          expect(files.opened, isEmpty);
        } else {
          expect(files.listed, ['', '']);
          expect(files.opened, ['a.txt']);
        }
      },
    );
  }

  testWidgets(
    'a directory entry remains valid while another tab is edited in the same listing',
    (tester) async {
      await mount(tester);
      await tap(tester, 'file.b.txt');
      final draft = work.current!;
      final down = await tester.startGesture(
        tester.getCenter(_key('file.a.txt')),
      );
      await tester.pump(const Duration(milliseconds: 25));
      draft.text.text = 'keep my other edit';
      await tester.pump();
      await down.up();
      await tester.pumpAndSettle();
      expect(files.listed, ['']);
      expect(files.opened, ['b.txt', 'a.txt']);
      expect(work.current!.path, 'a.txt');
      expect(draft.text.text, 'keep my other edit');
      expect(draft.dirty, isTrue);
      expect(files.store.writes, 0);
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets(
    'a former first action stays retired even after a tab opens and closes in one frame',
    (tester) async {
      await mount(tester);
      await work.open('b.txt');
      expect(work.close(work.current!), isTrue);
      await tester.tap(_key('openFirst'));
      await tester.pumpAndSettle();
      expect(files.opened, ['b.txt']);
      expect(work.tabs, isEmpty);
      await tap(tester, 'openFirst');
      expect(files.opened, ['b.txt', 'a.txt']);
      expect(files.store.writes, 0);
    },
  );

  testWidgets(
    'same-name project replacement revokes captured file, folder and empty-state actions',
    (tester) async {
      await mount(tester);
      final old = [
        tester.widget<InkWell>(_key('file.a.txt')).onTap!,
        tester.widget<InkWell>(_key('file.src')).onTap!,
        tester.widget<TextButton>(_key('openFirst')).onPressed!,
      ];
      final other = _Probe();
      final replacement = WorkspaceController(
        project: work.project,
        files: other,
      );
      addTearDown(replacement.dispose);
      await tester.pumpWidget(
        MaterialApp(home: IdeShell(controller: replacement)),
      );
      await tester.pumpAndSettle();
      for (final action in old) {
        action();
      }
      await tester.pumpAndSettle();
      expect(files.opened, isEmpty);
      expect(files.listed, ['']);
      expect(other.opened, isEmpty);
      expect(other.listed, ['']);
      expect(work.tabs, isEmpty);
      expect(replacement.tabs, isEmpty);
      expect(tester.takeException(), isNull);
      await tap(tester, 'openFirst');
      expect(other.opened, ['a.txt']);
      expect(files.opened, isEmpty);
      expect(files.store.writes + other.store.writes, 0);
    },
  );
}

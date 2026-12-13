import 'package:flutter/services.dart' show LogicalKeyboardKey, SystemChannels;
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:tianxuan_flutter_ui/tianxuan_flutter_ui.dart';

import 'support/memory_files.dart';

Finder _key(String name) => find.byKey(ValueKey('ide.' + name));

class _Routes extends NavigatorObserver {
  int pushed = 0;
  @override
  void didPush(Route<dynamic> route, Route<dynamic>? previousRoute) {
    super.didPush(route, previousRoute);
    pushed++;
  }
}

void main() {
  late MemoryFiles files;
  late WorkspaceController work;
  late EditorBuffer a;
  late EditorBuffer b;
  late List<Object?> copied;
  late _Routes routes;

  Future<void> mount(WidgetTester tester, {bool dirty = true}) async {
    final messenger = tester.binding.defaultBinaryMessenger;
    copied = [];
    messenger.setMockMethodCallHandler(SystemChannels.platform, (call) async {
      if (call.method == 'Clipboard.setData') copied.add(call.arguments);
      // The entire platform channel is synthetic, including clipboard reads.
      return null;
    });
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(960, 720);
    routes = _Routes();
    files = MemoryFiles();
    work = WorkspaceController(project: 'desk', files: files);
    addTearDown(() {
      messenger.setMockMethodCallHandler(SystemChannels.platform, null);
      work.dispose();
      tester.view.resetDevicePixelRatio();
      tester.view.resetPhysicalSize();
    });
    await work.open('a.txt');
    a = work.current!;
    if (dirty) a.text.text = 'draft A';
    await work.open('b.txt');
    b = work.current!..text.text = 'draft B';
    work.select(a);
    await tester.pumpWidget(
      MaterialApp(
        navigatorObservers: [routes],
        home: IdeShell(controller: work),
      ),
    );
    await tester.pumpAndSettle();
    expect(routes.pushed, 1);
  }

  void unchanged({bool dirty = true, EditorBuffer? active}) {
    expect(files.writes, 0);
    expect(copied, isEmpty);
    expect(files.data['a.txt'], 'alpha');
    expect(files.data['b.txt'], 'beta');
    expect(work.tabs, [a, b]);
    expect(work.current, same(active ?? b));
    expect(a.text.text, dirty ? 'draft A' : 'alpha');
    expect(a.dirty, dirty);
    expect(b.text.text, 'draft B');
    expect(b.dirty, isTrue);
    expect(routes.pushed, 1);
    expect(_key('inFile.query'), findsNothing);
  }

  // No frame is pumped between changing the active buffer and sending the
  // event. The target in the element tree is still the old visible button.
  Future<void> beforePaint(WidgetTester tester, Finder target) async {
    expect(target.hitTestable(), findsOneWidget);
    await tester.tap(target);
    final error = tester.takeException();
    await tester.pumpAndSettle();
    expect(error, isNull);
    expect(tester.takeException(), isNull);
  }

  testWidgets(
    'an old options button cannot observe a disposed editor before repaint',
    (tester) async {
      await mount(tester);
      expect(work.close(a, discard: true), isTrue);
      await beforePaint(tester, _key('options'));
      expect(routes.pushed, 1);
      expect(_key('wrap'), findsNothing);
      expect(work.tabs, [b]);
      expect(b.text.text, 'draft B');
      expect(files.writes, 0);
      expect(copied, isEmpty);
    },
  );

  for (final (action, button) in <(String, Finder)>[
    ('options', _key('options')),
    ('copy', find.byTooltip('复制全文')),
    ('save', _key('save')),
    ('close', _key('close')),
    ('find', _key('inFile')),
    ('go to line', _key('lines')),
  ]) {
    testWidgets('before repaint: stale $action cannot act on either tab', (
      tester,
    ) async {
      final dirty = action != 'close';
      await mount(tester, dirty: dirty);
      work.select(b);
      await beforePaint(tester, button);
      unchanged(dirty: dirty);
    });
  }

  for (final (name, modifier, letter) in [
    ('Ctrl+S', LogicalKeyboardKey.controlLeft, LogicalKeyboardKey.keyS),
    ('Cmd+S', LogicalKeyboardKey.metaLeft, LogicalKeyboardKey.keyS),
    ('Ctrl+F', LogicalKeyboardKey.controlLeft, LogicalKeyboardKey.keyF),
    ('Cmd+G', LogicalKeyboardKey.metaLeft, LogicalKeyboardKey.keyG),
  ]) {
    testWidgets(
      'before repaint: $name from the old field cannot target A or B',
      (tester) async {
        await mount(tester);
        await tester.showKeyboard(_key('text'));
        await tester.pumpAndSettle();
        expect(
          tester.widget<TextField>(_key('text')).focusNode!.hasPrimaryFocus,
          isTrue,
        );
        await tester.sendKeyDownEvent(modifier);
        work.select(b);
        await tester.sendKeyEvent(letter);
        await tester.sendKeyUpEvent(modifier);
        await tester.pumpAndSettle();
        expect(tester.takeException(), isNull);
        unchanged();
      },
    );
  }

  testWidgets('before repaint: A to B and back does not revive a save', (
    tester,
  ) async {
    await mount(tester);
    work.select(b);
    work.select(a);
    await beforePaint(tester, _key('save'));
    unchanged(active: a);
  });

  testWidgets('reopening the same path does not copy the closed draft', (
    tester,
  ) async {
    await mount(tester);
    expect(work.close(a, discard: true), isTrue);
    await work.open('a.txt');
    final replacement = work.current!..text.text = 'replacement A';
    await beforePaint(tester, find.byTooltip('复制全文'));
    expect(copied, isEmpty);
    expect(files.writes, 0);
    expect(work.current, same(replacement));
    expect(replacement.text.text, 'replacement A');
    expect(b.text.text, 'draft B');
  });

  testWidgets(
    'a replaced workbench cannot use a captured save on the old project',
    (tester) async {
      await mount(tester);
      final save = tester.widget<IconButton>(_key('save')).onPressed!;
      final other = MemoryFiles();
      final replacement = WorkspaceController(
        project: work.project,
        files: other,
      );
      addTearDown(replacement.dispose);
      await replacement.open('a.txt');
      replacement.current!.text.text = 'replacement A';
      await tester.pumpWidget(
        MaterialApp(
          navigatorObservers: [routes],
          home: IdeShell(controller: replacement),
        ),
      );
      await tester.pumpAndSettle();
      save();
      await tester.pumpAndSettle();
      unchanged(active: a);
      expect(other.writes, 0);
      expect(replacement.current!.text.text, 'replacement A');
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets(
    'a stale retry cannot reopen a failed document over the current draft',
    (tester) async {
      await mount(tester);
      await work.open('missing.txt');
      final failed = work.current!;
      await tester.pumpAndSettle();
      expect(failed.fault, WorkspaceFault.opening);
      final before = files.reads;
      work.select(b);
      await beforePaint(tester, find.text('重试'));
      expect(files.reads, before);
      expect(work.current, same(b));
      expect(work.tabs, [a, b, failed]);
      expect(b.text.text, 'draft B');
      expect(files.writes, 0);
      expect(copied, isEmpty);
    },
  );

  for (final (action, button) in <(String, Finder)>[
    ('copy', find.byTooltip('复制全文')),
    ('save', _key('save')),
    ('close', _key('close')),
    ('options', _key('options')),
    ('find', _key('inFile')),
    ('restore', _key('restore')),
  ]) {
    testWidgets(
      'pointer down on A then release over rendered B cannot redirect $action',
      (tester) async {
        await mount(tester);
        expect(button.hitTestable(), findsOneWidget);
        final gesture = await tester.startGesture(tester.getCenter(button));
        await tester.pump(const Duration(milliseconds: 25));
        work.select(b);
        await tester.pump();
        expect(tester.widget<TextField>(_key('text')).controller, same(b.text));
        await gesture.up();
        await tester.pumpAndSettle();
        expect(tester.takeException(), isNull);
        unchanged();
      },
    );
  }
}

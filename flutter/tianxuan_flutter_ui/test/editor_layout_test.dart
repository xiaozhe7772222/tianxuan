import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:tianxuan_flutter_ui/tianxuan_flutter_ui.dart';

import 'support/memory_files.dart';

Finder _key(String name) => find.byKey(ValueKey('ide.' + name));

void main() {
  late MemoryFiles files;
  late WorkspaceController work;
  late EditorBuffer active;
  final document = List.generate(
    100,
    (line) => '$line ' + 'long line ' * 12,
  ).join('\n');
  const range = TextSelection(baseOffset: 15, extentOffset: 26);

  Future<void> mount(
    WidgetTester tester, {
    Size size = const Size(1280, 720),
  }) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = size;
    files = MemoryFiles();
    work = WorkspaceController(project: 'layout', files: files);
    addTearDown(() {
      work.dispose();
      tester.view.resetDevicePixelRatio();
      tester.view.resetPhysicalSize();
      tester.view.resetViewInsets();
      tester.platformDispatcher.clearTextScaleFactorTestValue();
    });
    for (var i = 0; i < 5; i++) {
      final path = 'file$i.txt';
      files.data[path] = document;
      await work.open(path);
    }
    active = work.current!;
    active.text.text = document + '!';
    active.text.selection = range;
    await tester.pumpWidget(
      MaterialApp(
        home: IdeShell(
          controller: work,
          surfaces: IdeSurfaces(
            terminal: (_, session) => const Text('fixture'),
          ),
        ),
      ),
    );
    await tester.pumpAndSettle();
  }

  Future<void> press(WidgetTester tester, Finder target) async {
    await tester.tap(target);
    await tester.pumpAndSettle();
  }

  Future<void> resize(WidgetTester tester, double width, double height) async {
    tester.view.physicalSize = Size(width, height);
    await tester.pumpAndSettle();
    expect(tester.takeException(), isNull);
  }

  ScrollPosition axis(WidgetTester tester, Axis axis) {
    final scrolls = find.descendant(
      of: _key('horizontal'),
      matching: find.byType(Scrollable),
    );
    return tester
        .stateList<ScrollableState>(scrolls)
        .map((state) => state.position)
        .singleWhere((position) => position.axis == axis);
  }

  Future<void> move(WidgetTester tester, double x, double y) async {
    axis(tester, Axis.horizontal).jumpTo(x);
    axis(tester, Axis.vertical).jumpTo(y);
    await tester.pumpAndSettle();
  }

  void expectOffset(WidgetTester tester, double x, double y) {
    expect(axis(tester, Axis.horizontal).pixels, closeTo(x, .5));
    expect(axis(tester, Axis.vertical).pixels, closeTo(y, .5));
  }

  void unchanged() {
    expect(work.current, same(active));
    expect(active.text.text, document + '!');
    expect(active.text.selection, range);
    expect(active.dirty, isTrue);
    expect(active.savedText, document);
    expect(files.writes, 0);
    expect(files.reads, 5);
  }

  testWidgets(
    'UI-10 regression: active tab remains reachable across split, fold and rotation',
    (tester) async {
      await mount(tester);
      final tab = _key('tab.file4.txt');
      expect(tab.hitTestable(), findsOneWidget);
      await press(tester, _key('panel.terminal'));
      expect(tab.hitTestable(), findsOneWidget);
      await resize(tester, 960, 500);
      expect(tab.hitTestable(), findsOneWidget);
      await press(tester, find.byTooltip('收起文件栏'));
      expect(_key('files'), findsNothing);
      expect(tab.hitTestable(), findsOneWidget);
      await press(tester, find.byTooltip('展开文件栏'));
      expect(_key('files'), findsOneWidget);
      expect(tab.hitTestable(), findsOneWidget);
      await resize(tester, 959, 500);
      expect(tab, findsNothing);
      await resize(tester, 960, 500);
      expect(tab.hitTestable(), findsOneWidget);
      await press(tester, _key('panel.editor'));
      for (final width in [320, 599, 600, 839, 840, 960, 1280]) {
        await resize(tester, width.toDouble(), 620);
        expect(tab.hitTestable(), findsOneWidget);
        unchanged();
      }
    },
  );

  testWidgets(
    'UI-10 regression: each open file keeps its own two scroll offsets',
    (tester) async {
      await mount(tester);
      await move(tester, 254, 760);
      await press(tester, _key('tab.file1.txt'));
      expectOffset(tester, 0, 0);
      await move(tester, 96, 220);
      await press(tester, _key('tab.file4.txt'));
      expectOffset(tester, 254, 760);
      unchanged();
      await press(tester, _key('tab.file1.txt'));
      expectOffset(tester, 96, 220);
      await press(tester, _key('tab.file4.txt'));
      expectOffset(tester, 254, 760);
      unchanged();
    },
  );

  testWidgets(
    'UI-10 regression: the hidden 959dp editor cannot erase a right-edge position',
    (tester) async {
      await mount(tester, size: const Size(960, 540));
      await press(tester, _key('panel.terminal'));
      final aim = axis(tester, Axis.horizontal).maxScrollExtent - 8;
      await move(tester, aim, 760);
      expectOffset(tester, aim, 760);
      await resize(tester, 959, 540);
      expect(_key('horizontal'), findsNothing);
      await resize(tester, 960, 540);
      expectOffset(tester, aim, 760);
      await press(tester, find.byTooltip('收起文件栏'));
      final limit = axis(tester, Axis.horizontal).maxScrollExtent;
      expect(limit, lessThan(aim));
      expectOffset(tester, limit, 760);
      await press(tester, find.byTooltip('展开文件栏'));
      expectOffset(tester, aim, 760);
      unchanged();
    },
  );

  testWidgets(
    'UI-10 regression: height changes clamp and restore a near-bottom position',
    (tester) async {
      await mount(tester, size: const Size(840, 310));
      final aim = axis(tester, Axis.vertical).maxScrollExtent - 12;
      await move(tester, 120, aim);
      await resize(tester, 840, 720);
      final limit = axis(tester, Axis.vertical).maxScrollExtent;
      expect(limit, lessThan(aim));
      expectOffset(tester, 120, limit);
      await resize(tester, 840, 310);
      expectOffset(tester, 120, aim);
      unchanged();
    },
  );

  testWidgets('explicit scrolling after a clamp supersedes the old position', (
    tester,
  ) async {
    await mount(tester, size: const Size(960, 320));
    await press(tester, _key('panel.terminal'));
    await move(
      tester,
      axis(tester, Axis.horizontal).maxScrollExtent - 2,
      axis(tester, Axis.vertical).maxScrollExtent - 2,
    );
    await press(tester, find.byTooltip('收起文件栏'));
    await resize(tester, 960, 640);
    await move(tester, 98, 242);
    await press(tester, find.byTooltip('展开文件栏'));
    await resize(tester, 960, 320);
    expectOffset(tester, 98, 242);
    unchanged();
  });

  testWidgets(
    'closing and reopening the same path never revives a former buffer position',
    (tester) async {
      await mount(tester);
      await move(tester, 170, 610);
      expect(work.close(active, discard: true), isTrue);
      await work.open('file4.txt');
      await tester.pumpAndSettle();
      expect(work.current, isNot(same(active)));
      expectOffset(tester, 0, 0);
      expect(work.current!.text.text, document);
      expect(work.current!.dirty, isFalse);
      expect(files.reads, 6);
      expect(files.writes, 0);
    },
  );

  testWidgets('shrinking the document invalidates a now-impossible position', (
    tester,
  ) async {
    await mount(tester);
    await move(tester, 180, 820);
    active.text.text = 'short';
    await tester.pumpAndSettle();
    expectOffset(tester, 0, 0);
    active.text.text = document + '?';
    await tester.pumpAndSettle();
    expectOffset(tester, 0, 0);
    expect(files.writes, 0);
  });

  testWidgets(
    'manual tab-strip scrolling is not undone by unrelated editor updates',
    (tester) async {
      await mount(tester, size: const Size(320, 620));
      final strip = Scrollable.of(
        tester.element(_key('tab.file4.txt')),
        axis: Axis.horizontal,
      ).position;
      expect(strip.maxScrollExtent, greaterThan(300));
      strip.jumpTo(0);
      await tester.pumpAndSettle();
      expect(_key('tab.file0.txt').hitTestable(), findsOneWidget);
      work.setEditorFont(active, 16);
      await tester.pumpAndSettle();
      expect(strip.pixels, 0);
      expect(active.font, 16);
      unchanged();
    },
  );

  testWidgets(
    'fold and overlay boundaries preserve content, range and display options',
    (tester) async {
      await mount(tester, size: const Size(840, 600));
      work.setEditorFont(active, 18);
      work.toggleEditorWrap(active);
      await tester.pumpAndSettle();
      await press(tester, _key('panel.terminal'));
      expect(_key('horizontal'), findsNothing);
      await press(tester, find.byTooltip('收起文件栏'));
      expect(_key('horizontal'), findsOneWidget);
      await press(tester, find.byTooltip('展开文件栏'));
      await resize(tester, 959, 260);
      expect(_key('horizontal'), findsNothing);
      await resize(tester, 960, 260);
      expect(_key('horizontal'), findsOneWidget);
      await press(tester, _key('panel.editor'));
      tester.platformDispatcher.textScaleFactorTestValue = 1.6;
      for (final height in [720, 279, 240, 164, 128, 100, 720]) {
        await resize(tester, 320, height.toDouble());
        expect(active.wrap, isTrue);
        expect(active.font, 18);
        unchanged();
      }
    },
  );
}

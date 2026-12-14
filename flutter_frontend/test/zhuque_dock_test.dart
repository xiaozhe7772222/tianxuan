import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:tianxuan_flutter_frontend/visual/zhuque_dock.dart';

Finder _by(String key, {bool hidden = false}) =>
    find.byKey(ValueKey(key), skipOffstage: !hidden);
Finder _pane(String name) => _by('dock-pane-$name');

Future<void> _mount(
  WidgetTester tester,
  Size size, {
  DockStar initial = DockStar.chat,
  double scale = 1,
  TextDirection direction = TextDirection.ltr,
  Brightness brightness = Brightness.dark,
  Map<DockStar, Widget>? panes,
  List<DockStar> pins = const [],
}) async {
  tester.view.devicePixelRatio = 1;
  tester.view.physicalSize = size;
  addTearDown(tester.view.reset);
  await tester.pumpWidget(
    MaterialApp(
      theme: zhuqueTheme(brightness),
      home: Builder(
        builder: (context) => MediaQuery(
          data: MediaQuery.of(context)
              .copyWith(textScaler: TextScaler.linear(scale)),
          child: Directionality(
            textDirection: direction,
            child: ZhuqueDock(
              initialStar: initial,
              initialPins: pins,
              sessionRailBuilder: (openChat) => TextButton(
                key: const ValueKey('catalog-probe'),
                onPressed: openChat,
                child: const Text('目录'),
              ),
              title: '试验工作区/中文超长名称_αβγ_sufficiently_long_to_ellipsis',
              panes:
                  panes ??
                  {for (final star in DockStar.values) star: _Probe(star)},
            ),
          ),
        ),
      ),
    ),
  );
  await tester.pumpAndSettle();
  expect(tester.takeException(), isNull);
}

class _Probe extends StatefulWidget {
  const _Probe(this.star);
  final DockStar star;

  @override
  State<_Probe> createState() => _ProbeState();
}

class _ProbeState extends State<_Probe> {
  int builds = 0;
  int presses = 0;
  bool visible = false;
  final transitions = <bool>[];

  @override
  Widget build(BuildContext context) {
    builds++;
    visible = TickerMode.valuesOf(context).enabled;
    if (transitions.lastOrNull != visible) transitions.add(visible);
    final name = widget.star.name;
    return ListView(
      key: ValueKey('scroll-$name'),
      children: [
        TextButton(
          key: ValueKey('press-$name'),
          onPressed: () => setState(() => presses++),
          child: Text('$name:$presses'),
        ),
        for (int i = 0; i < 40; i++)
          SizedBox(height: 44, child: Text('$name-$i')),
      ],
    );
  }
}

Future<void> _tap(WidgetTester tester, String key) async {
  await tester.tap(_by(key));
  await tester.pumpAndSettle();
  expect(tester.takeException(), isNull);
}

Future<void> _move(
  WidgetTester t,
  String source,
  String target,
  String edge,
) async {
  final gesture = await t.startGesture(t.getCenter(_by('dock-drag-$source')));
  await gesture.moveBy(const Offset(28, 20));
  await t.pump();
  final zone = _by('dock-drop-$target-$edge');
  expect(zone, findsOneWidget);
  await gesture.moveTo(t.getCenter(zone));
  await t.pump();
  await gesture.up();
  await t.pumpAndSettle();
  expect(t.takeException(), isNull);
}

void main() {
  testWidgets(
    'rotation interrupts a dragged header or rail without a stranded overlay',
    (t) async {
      await _mount(t, const Size(1280, 800));
      for (final rail in [false, true]) {
        final handle = rail
            ? find.descendant(
                of: _by('dock-rail'),
                matching: _by('dock-tab-browser'),
              )
            : _by('dock-drag-chat');
        final gesture = await t.startGesture(t.getCenter(handle));
        if (rail) await t.pump(const Duration(milliseconds: 600));
        await gesture.moveBy(const Offset(32, 24));
        await t.pump();
        expect(
          _by('dock-drop-chat-leading'),
          findsOneWidget,
          reason: 'activate drag: rail=$rail',
        );
        // The drag source unmounts before Flutter delivers the pointer-up.
        t.view.physicalSize = const Size(412, 915);
        await t.pump();
        expect(handle, findsNothing);
        await gesture.up();
        await t.pumpAndSettle();
        t.view.physicalSize = const Size(1280, 800);
        await t.pumpAndSettle();
        expect(
          _by('dock-drop-chat-leading'),
          findsNothing,
          reason: 'release drag: rail=$rail',
        );
        expect(_by('press-chat').hitTestable(), findsOneWidget);
        expect(t.takeException(), isNull);
      }
    },
  );

  for (final size in const [Size(1280, 800), Size(1600, 1000)]) {
    testWidgets('all eight tool identities: solo, pair and restore at $size', (
      t,
    ) async {
      await _mount(t, size);
      final dock = t.state<ZhuqueDockState>(find.byType(ZhuqueDock));
      for (final star in DockStar.values) {
        final name = star.name;
        final other = star == DockStar.workspace ? 'chat' : 'workspace';
        dock.place(star, DockPlacement.stage);
        await t.pumpAndSettle();
        final old = t.getRect(_pane(name));
        final probe = t.state<_ProbeState>(
          find.descendant(of: _pane(name), matching: find.byType(_Probe)),
        );
        await _tap(t, 'dock-solo-$name');
        expect(t.getRect(_pane(name)), Offset.zero & size);
        expect(_by('dock-rail'), findsNothing);
        await _tap(t, 'dock-pair-$name');
        await t.ensureVisible(_by('dock-add-$other'));
        await _tap(t, 'dock-add-$other');
        expect(
          t.getRect(_pane(name)).right,
          lessThan(t.getRect(_pane(other)).left),
        );
        await _tap(t, 'dock-solo-$name');
        expect(t.getRect(_pane(name)), old);
        expect(_pane(other), findsNothing);
        expect(_by('dock-pane-$name', hidden: true), findsOneWidget);
        expect(
          t.state<_ProbeState>(
            find.descendant(of: _pane(name), matching: find.byType(_Probe)),
          ),
          same(probe),
        );
      }
    });
  }

  testWidgets('real pointer drop, one browser state, focus return and scroll', (
    t,
  ) async {
    await _mount(t, const Size(1280, 800), pins: const [DockStar.browser]);
    final browser = _pane('browser'), chat = _pane('chat');
    final state = t.state<_ProbeState>(
      find.descendant(of: browser, matching: find.byType(_Probe)),
    );
    final list = find
        .descendant(
          of: _by('scroll-browser'),
          matching: find.byType(Scrollable),
        )
        .first;
    final old = t.state<ScrollableState>(list);
    old.position.jumpTo(182);
    await t.pump();
    await t.drag(_by('dock-grip-horizontal-0'), const Offset(-90, 0));
    await t.pumpAndSettle();
    final before = t.getRect(browser);
    await _tap(t, 'dock-solo-browser');
    await _tap(t, 'dock-pair-browser');
    await _tap(t, 'dock-add-chat');
    await _move(t, 'browser', 'chat', 'below');
    expect(t.getRect(browser).top, greaterThan(t.getRect(chat).bottom));
    await _move(t, 'browser', 'chat', 'above');
    expect(t.getRect(browser).bottom, lessThan(t.getRect(chat).top));
    await _move(t, 'browser', 'chat', 'leading');
    expect(t.getRect(browser).right, lessThan(t.getRect(chat).left));
    await _move(t, 'browser', 'chat', 'trailing');
    expect(t.getRect(browser).left, greaterThan(t.getRect(chat).right));
    await _move(t, 'browser', 'chat', 'stage');
    expect(t.getRect(browser).right, lessThan(t.getRect(chat).left));
    await _tap(t, 'dock-solo-browser');
    expect(t.getRect(browser), before);
    expect(t.state<ScrollableState>(list), same(old));
    expect(old.position.pixels, closeTo(182, .1));
    expect(state.transitions, [true]);
    await _tap(t, 'dock-tab-browser');
    t.view.physicalSize = const Size(412, 915);
    await t.pumpAndSettle();
    expect(browser, findsOneWidget);
    expect(state.transitions, [true]);
    await _tap(t, 'dock-tab-chat');
    expect(state.transitions, [true, false]);
    t.view.physicalSize = const Size(1600, 1000);
    await t.pumpAndSettle();
    expect(state.transitions, [true, false, true]);
    expect(_by('dock-pane-browser', hidden: true), findsOneWidget);
    expect(t.state<ScrollableState>(list), same(old));
    expect(old.position.pixels, closeTo(182, .1));
  });

  for (final size in const [
    Size(360, 800),
    Size(412, 915),
    Size(1280, 800),
    Size(1600, 1000),
  ]) {
    testWidgets('adaptive shell, seven destinations at $size', (tester) async {
      final wide = size.width > size.height;
      await _mount(tester, size);
      expect(_by(wide ? 'dock-rail' : 'dock-bottom'), findsOneWidget);
      for (final star in DockStar.values.take(7)) {
        final target = _by('dock-tab-${star.name}');
        expect(target, findsOneWidget);
        expect(tester.getSize(target).width, greaterThanOrEqualTo(48));
        expect(tester.getSize(target).height, greaterThanOrEqualTo(48));
      }
      expect(_pane('chat'), findsOneWidget);
      expect(_pane('workspace'), findsNothing);
      expect(_pane('terminal'), findsNothing);
      expect(_by('catalog-probe'), wide ? findsOneWidget : findsNothing);
      expect(_by('dock-pane-browser', hidden: true), findsNothing);
      if (wide) {
        final initial = tester.getSize(_pane('chat')).width;
        expect(initial, greaterThanOrEqualTo(360));
        await _tap(tester, 'dock-fold');
        expect(tester.getSize(_pane('chat')).width, greaterThan(initial));
        await _tap(tester, 'dock-fold');
      }
      await _tap(tester, 'dock-capsule');
      expect(_by('dock-sheet'), findsOneWidget);
      await tester.ensureVisible(_by('dock-open-browser'));
      await _tap(tester, 'dock-open-browser');
      expect(_pane('browser'), findsOneWidget);
      expect(_by('dock-sheet'), findsNothing);
    });
  }

  testWidgets(
    'workspace-first host remains one full stage with an optional catalog',
    (tester) async {
      await _mount(tester, const Size(360, 800), initial: DockStar.workspace);
      expect(_pane('workspace'), findsOneWidget);
      expect(_pane('chat'), findsNothing);
      tester.view.physicalSize = const Size(1280, 800);
      await tester.pumpAndSettle();
      expect(_pane('workspace'), findsOneWidget);
      expect(_pane('chat'), findsNothing);
      expect(_pane('terminal'), findsNothing);
      expect(_by('catalog-probe'), findsOneWidget);
      await _tap(tester, 'catalog-probe');
      expect(_pane('chat'), findsOneWidget);
      expect(_pane('workspace'), findsNothing);
      await _tap(tester, 'dock-current-project');
      expect(_pane('workspace'), findsOneWidget);
      await _tap(tester, 'dock-terminal');
      expect(
        tester.getRect(_pane('terminal')).top,
        greaterThan(tester.getRect(_pane('workspace')).bottom),
      );
      await _tap(tester, 'dock-terminal');
      expect(_pane('terminal'), findsNothing);
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets(
    'retains the same state, disables tickers when hidden and rotates',
    (tester) async {
      await _mount(tester, const Size(360, 800));
      await _tap(tester, 'press-chat');
      final probe = tester.state<_ProbeState>(find.byType(_Probe));
      expect(probe.visible, isTrue);
      await _tap(tester, 'dock-tab-browser');
      expect(probe.visible, isFalse);
      expect(_by('dock-pane-chat', hidden: true), findsOneWidget);
      expect(_pane('chat'), findsNothing);
      await _tap(tester, 'dock-tab-chat');
      expect(probe.visible, isTrue);
      tester.view.physicalSize = const Size(1280, 800);
      await tester.pumpAndSettle();
      expect(find.text('chat:1'), findsOneWidget);
      await _tap(tester, 'dock-terminal');
      await _tap(tester, 'dock-solo-terminal');
      expect(_pane('terminal'), findsOneWidget);
      expect(_pane('chat'), findsNothing);
      await _tap(tester, 'dock-solo-terminal');
      expect(find.text('chat:1'), findsOneWidget);
      expect(probe.mounted, isTrue);
    },
  );

  for (final direction in TextDirection.values) {
    testWidgets(
      '$direction drag respects minimums, rebound and pane isolation',
      (tester) async {
        await _mount(
          tester,
          const Size(1280, 800),
          direction: direction,
          pins: const [DockStar.workspace, DockStar.terminal],
        );
        final grip = _by('dock-grip-horizontal-0');
        final first = tester.getSize(_pane('workspace')).width;
        final probe = tester.state<_ProbeState>(
          find.descendant(of: _pane('terminal'), matching: find.byType(_Probe)),
        );
        final builds = probe.builds;
        final dir = direction == TextDirection.ltr ? 1 : -1;
        final drag = await tester.startGesture(tester.getCenter(grip));
        await drag.moveBy(Offset(dir * 28.0, 0));
        await drag.moveBy(Offset(dir * 600.0, 0));
        await tester.pump();
        expect(tester.getSize(_pane('workspace')).width, greaterThan(first));
        expect(tester.getSize(_pane('chat')).width, closeTo(360, .01));
        for (int i = 0; i < 4; i++) {
          await drag.moveBy(Offset(-dir * .5, 0));
        }
        await tester.pump();
        expect(tester.getSize(_pane('chat')).width, closeTo(362, .01));
        await drag.up();
        // The grip also supports double-tap reset. Advance the recognizer's
        // minimum interval before verifying no unrelated pane was rebuilt.
        await tester.pumpAndSettle();
        expect(
          probe.builds,
          builds,
          reason: 'unaffected child must not rebuild',
        );
        expect(tester.takeException(), isNull);
      },
    );
  }

  testWidgets('arbitrary splits can place six panes, with a resizable row', (
    tester,
  ) async {
    await _mount(tester, const Size(1280, 800));
    final dock = tester.state<ZhuqueDockState>(find.byType(ZhuqueDock));
    dock.place(DockStar.workspace, DockPlacement.leading);
    dock.place(DockStar.browser, DockPlacement.trailing);
    dock.place(DockStar.git, DockPlacement.below, target: DockStar.workspace);
    dock.place(DockStar.terminal, DockPlacement.below, target: DockStar.chat);
    dock.place(
      DockStar.diagnostics,
      DockPlacement.below,
      target: DockStar.browser,
    );
    await tester.pumpAndSettle();
    final rects = <Rect>[];
    for (final name in [
      'chat',
      'workspace',
      'terminal',
      'browser',
      'git',
      'diagnostics',
    ]) {
      final rect = tester.getRect(_pane(name));
      expect(rect.width, greaterThanOrEqualTo(name == 'chat' ? 360 : 280));
      expect(rect.height, greaterThanOrEqualTo(208));
      for (final other in rects) {
        expect(rect.overlaps(other), isFalse);
      }
      rects.add(rect);
    }
    await tester.drag(_by('dock-grip-vertical-2'), const Offset(0, 120));
    await tester.pumpAndSettle();
    expect(
      tester.getSize(_pane('workspace')).height,
      greaterThan(rects[1].height),
    );
    expect(tester.takeException(), isNull);
  });

  testWidgets('each pane has its own scroll position', (tester) async {
    await _mount(
      tester,
      const Size(1600, 1000),
      pins: const [DockStar.workspace],
    );
    final first = tester.getTopLeft(find.text('chat-1'));
    await tester.drag(_by('scroll-workspace'), const Offset(0, -280));
    await tester.pumpAndSettle();
    expect(tester.getTopLeft(find.text('chat-1')), first);
    expect(find.text('workspace-1').hitTestable(), findsNothing);
    expect(tester.takeException(), isNull);
  });

  testWidgets('large-font portrait, IME, split screen and light theme', (
    tester,
  ) async {
    await _mount(
      tester,
      const Size(320, 720),
      scale: 2,
      brightness: Brightness.light,
    );
    await _tap(tester, 'dock-capsule');
    await _tap(tester, 'dock-open-chat');
    tester.view.physicalSize = const Size(768, 1024);
    tester.view.viewInsets = const FakeViewPadding(bottom: 556);
    await tester.pumpAndSettle();
    expect(_by('dock-rail'), findsNothing);
    expect(_by('dock-bottom'), findsOneWidget);
    tester.view.viewInsets = FakeViewPadding.zero;
    for (final width in [600.0, 848.0, 863.0, 864.0, 928.0, 1024.0]) {
      tester.view.physicalSize = Size(width, 540);
      await tester.pumpAndSettle();
      expect(tester.getSize(_pane('chat')).width, greaterThanOrEqualTo(360));
      expect(tester.takeException(), isNull);
    }
  });

  testWidgets('missing panes stay disabled rather than reporting a status', (
    tester,
  ) async {
    await _mount(
      tester,
      const Size(360, 800),
      panes: const {DockStar.chat: Text('已注入')},
    );
    await _tap(tester, 'dock-tab-terminal');
    expect(find.text('已注入'), findsOneWidget);
    expect(_by('dock-diagnostics'), findsNothing);
    await _tap(tester, 'dock-capsule');
    expect(find.text('未接'), findsNWidgets(7));
    expect(tester.takeException(), isNull);
  });
}

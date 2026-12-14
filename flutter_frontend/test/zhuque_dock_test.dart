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
  List<DockStar> pins = const [DockStar.terminal, DockStar.workspace],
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

  @override
  Widget build(BuildContext context) {
    builds++;
    visible = TickerMode.valuesOf(context).enabled;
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

void main() {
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
      expect(_pane('workspace'), wide ? findsOneWidget : findsNothing);
      expect(_pane('terminal'), wide ? findsOneWidget : findsNothing);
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

  testWidgets('workspace-first host opens three panes only in landscape', (
    tester,
  ) async {
    await _mount(tester, const Size(360, 800), initial: DockStar.workspace);
    expect(_pane('workspace'), findsOneWidget);
    expect(_pane('chat'), findsNothing);
    tester.view.physicalSize = const Size(1280, 800);
    await tester.pumpAndSettle();
    expect(_pane('workspace'), findsOneWidget);
    expect(_pane('chat'), findsOneWidget);
    expect(_pane('terminal'), findsOneWidget);
    expect(tester.takeException(), isNull);
  });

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
        await _mount(tester, const Size(1280, 800), direction: direction);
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

  testWidgets('pin browser, Git and diagnostics; resize a secondary row', (
    tester,
  ) async {
    await _mount(tester, const Size(1280, 800));
    await _tap(tester, 'dock-capsule');
    for (final name in ['browser', 'git', 'diagnostics']) {
      final pin = find.descendant(
        of: _by('dock-sheet'),
        matching: _by('dock-pin-$name'),
      );
      await tester.ensureVisible(pin);
      await tester.tap(pin);
      await tester.pumpAndSettle();
    }
    await tester.tapAt(const Offset(2, 2));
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
      expect(rect.height, greaterThanOrEqualTo(288));
      for (final other in rects) {
        expect(rect.overlaps(other), isFalse);
      }
      rects.add(rect);
    }
    await tester.drag(_by('dock-grip-vertical-0'), const Offset(0, 120));
    await tester.pumpAndSettle();
    expect(
      tester.getSize(_pane('workspace')).height,
      greaterThan(rects[1].height),
    );
    expect(tester.takeException(), isNull);
  });

  testWidgets('each pane has its own scroll position', (tester) async {
    await _mount(tester, const Size(1600, 1000));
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

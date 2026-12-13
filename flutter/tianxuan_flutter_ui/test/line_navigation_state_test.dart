import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:tianxuan_flutter_ui/tianxuan_flutter_ui.dart';

import 'support/memory_files.dart';

Finder _key(String name) => find.byKey(ValueKey('ide.' + name));

void main() {
  late WorkspaceController work;
  late MemoryFiles files;

  Future<void> mount(
    WidgetTester tester, {
    String body = 'one\ntwo\nthree',
  }) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(1280, 640);
    files = MemoryFiles()..data['a.txt'] = body;
    work = WorkspaceController(project: 'same', files: files);
    addTearDown(() {
      work.dispose();
      tester.view.resetDevicePixelRatio();
      tester.view.resetPhysicalSize();
    });
    await work.open('a.txt');
    await tester.pumpWidget(
      MaterialApp(
        home: IdeShell(
          controller: work,
          surfaces: IdeSurfaces(
            terminal: (_, session) => const Text('host surface'),
          ),
        ),
      ),
    );
    await tester.pumpAndSettle();
  }

  Future<void> tap(WidgetTester tester, String key) async {
    await tester.tap(_key(key));
    await tester.pumpAndSettle();
    expect(tester.takeException(), isNull);
  }

  for (final fold in [true, false]) {
    testWidgets(
      'confirmed line is visible when the initial split folds: $fold',
      (tester) async {
        await mount(tester);
        await tap(tester, 'panel.terminal');
        final surface = tester.element(find.text('host surface'));
        await tap(tester, 'lines');
        await tester.enterText(_key('line.input'), '2');
        tester.view.physicalSize = Size(fold ? 840 : 960, 640);
        await tester.pumpAndSettle();
        await tap(tester, 'line.go');
        expect(_key('text').hitTestable(), findsOneWidget);
        expect(
          work.current!.text.selection,
          const TextSelection.collapsed(offset: 4),
        );
        expect(find.text('host surface'), fold ? findsNothing : findsOneWidget);
        expect(
          tester.element(find.text('host surface', skipOffstage: false)),
          same(surface),
        );
        expect(files.writes, 0);
      },
    );
  }

  testWidgets(
    'editor menu opens jump and query composition never commits a line',
    (tester) async {
      await mount(tester);
      await tap(tester, 'options');
      await tap(tester, 'line.menu');
      final input = tester.widget<TextField>(_key('line.input')).controller!;
      input.value = const TextEditingValue(
        text: '2',
        selection: TextSelection.collapsed(offset: 1),
        composing: TextRange(start: 0, end: 1),
      );
      await tester.pumpAndSettle();
      expect(tester.widget<IconButton>(_key('line.go')).onPressed, isNull);
      await tester.sendKeyEvent(LogicalKeyboardKey.enter);
      await tester.pumpAndSettle();
      expect(_key('line.input'), findsOneWidget);
      input.clearComposing();
      await tester.pumpAndSettle();
      await tap(tester, 'line.go');
      expect(work.current!.text.selection.baseOffset, 4);
      expect(files.writes, 0);
    },
  );

  testWidgets(
    'only the original line dialog is retired when its project changes',
    (tester) async {
      await mount(tester);
      await tap(tester, 'lines');
      await tester.enterText(_key('line.input'), '2');
      final overlay = showDialog<void>(
        context: tester.element(_key('line.input')),
        builder: (_) => const Dialog(child: Text('other dialog')),
      );
      await tester.pumpAndSettle();
      final other = WorkspaceController(project: 'same', files: MemoryFiles());
      addTearDown(other.dispose);
      await other.open('a.txt');
      final before = other.current!.text.value;
      await tester.pumpWidget(MaterialApp(home: IdeShell(controller: other)));
      await tester.pumpAndSettle();
      expect(find.text('other dialog'), findsOneWidget);
      expect(
        find.byKey(const ValueKey('ide.line.input'), skipOffstage: false),
        findsNothing,
      );
      await tester.binding.handlePopRoute();
      await tester.pumpAndSettle();
      await overlay;
      expect(other.current!.text.value, before);
      expect(files.writes, 0);
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets(
    'scrolled gutter contains just the visible source starts at their caret heights',
    (tester) async {
      final body = List.generate(180, (i) => 'row $i').join('\n');
      await mount(tester, body: body);
      final vertical = tester
          .stateList<ScrollableState>(
            find.descendant(
              of: _key('horizontal'),
              matching: find.byType(Scrollable),
            ),
          )
          .map((state) => state.position)
          .singleWhere((p) => p.axis == Axis.vertical);
      vertical.jumpTo(537);
      await tester.pumpAndSettle();
      final box = tester.renderObject<RenderBox>(_key('lines.paint'));
      final recorder = TestRecordingCanvas();
      box.paint(TestRecordingPaintingContext(recorder), Offset.zero);
      final offsets = [
        for (final call in recorder.invocations)
          if (call.invocation.memberName == #drawParagraph)
            (call.invocation.positionalArguments[1] as Offset).dy,
      ];
      final render = tester
          .state<EditableTextState>(find.byType(EditableText))
          .renderEditable;
      final origin =
          render.localToGlobal(Offset.zero) - box.localToGlobal(Offset.zero);
      final testGlyph = TextPainter(
        text: const TextSpan(
          text: '1',
          style: TextStyle(fontSize: 13, height: 1.54, fontFamily: 'monospace'),
        ),
        textDirection: TextDirection.ltr,
      )..layout();
      final expected = <double>[];
      for (final start in [
        0,
        for (final match in '\n'.allMatches(body)) match.end,
      ]) {
        final caret = render
            .getLocalRectForCaret(TextPosition(offset: start))
            .shift(origin);
        if (caret.top < box.size.height && caret.bottom > 0) {
          expected.add(caret.center.dy - testGlyph.height / 2);
        }
      }
      testGlyph.dispose();
      expect(expected, isNotEmpty);
      expect(expected.length, lessThan(180));
      expect(offsets.length, expected.length);
      for (var i = 0; i < expected.length; i++) {
        expect(offsets[i], closeTo(expected[i], .51));
      }
      expect(files.writes, 0);
    },
  );
}

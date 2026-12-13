import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:tianxuan_flutter_ui/tianxuan_flutter_ui.dart';

import 'support/memory_files.dart';

Finder _key(String name) => find.byKey(ValueKey('ide.' + name));

void main() {
  late WorkspaceController work;
  late MemoryFiles files;
  late EditorBuffer buffer;
  late EditableTextState editor;
  const draft = TextEditingValue(
    text: 'AB',
    selection: TextSelection(baseOffset: 2, extentOffset: 0),
  );

  EditableTextState input(WidgetTester tester) =>
      tester.state<EditableTextState>(
        find.descendant(of: _key('text'), matching: find.byType(EditableText)),
      );

  Future<void> mount(
    WidgetTester tester,
    double width,
    double scale, {
    double font = 28,
  }) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = Size(width, 400);
    tester.platformDispatcher.textScaleFactorTestValue = scale;
    files = MemoryFiles();
    work = WorkspaceController(project: 'sample', files: files);
    addTearDown(() {
      work.dispose();
      tester.view.resetViewInsets();
      tester.view.resetDevicePixelRatio();
      tester.view.resetPhysicalSize();
      tester.platformDispatcher.clearTextScaleFactorTestValue();
    });
    await work.open('a.txt');
    buffer = work.current!;
    work.setEditorFont(buffer, font);
    buffer.text.value = draft;
    await tester.pumpWidget(MaterialApp(home: IdeShell(controller: work)));
    await tester.pumpAndSettle();
    await tester.showKeyboard(_key('text'));
    await tester.pumpAndSettle();
    editor = input(tester);
  }

  Future<void> resize(WidgetTester tester, double height) async {
    tester.view.viewInsets = FakeViewPadding(bottom: 400 - height);
    await tester.pumpAndSettle();
    expect(tester.takeException(), isNull, reason: 'height $height');
  }

  Future<void> tap(WidgetTester tester, String name) async {
    expect(_key(name).hitTestable(), findsOneWidget);
    await tester.tap(_key(name));
    await tester.pumpAndSettle();
    expect(tester.takeException(), isNull);
  }

  void checkLine(WidgetTester tester, double font, double scale) {
    expect(work.current, same(buffer));
    expect(input(tester), same(editor));
    expect(buffer.text.value, draft);
    expect(buffer.font, font);
    expect(tester.widget<TextField>(_key('text')).style!.fontSize, font);
    final render = editor.renderEditable;
    expect(render.textScaler.scale(font), closeTo(font * scale, .001));
    expect(
      render.size.height,
      greaterThanOrEqualTo(render.preferredLineHeight),
    );
    final boxes = render.getBoxesForSelection(draft.selection);
    expect(boxes, isNotEmpty);
    for (final box in boxes) {
      expect(box.top, greaterThanOrEqualTo(0));
      expect(box.bottom, lessThanOrEqualTo(render.size.height));
    }
    expect(_key('text').hitTestable(), findsOneWidget);
    expect(_key('save').hitTestable(), findsOneWidget);
  }

  for (final (width, scale) in [
    (320, 1.6),
    (600, 2.0),
    (840, 2.0),
    (960, 1.6),
    (1280, 2.0),
  ]) {
    testWidgets(
      'zoom keeps the selection and saves once through 96dp at width $width and scale $scale',
      (tester) async {
        await mount(tester, width.toDouble(), scale);
        expect(_key('shortEditorTools'), findsNothing);
        checkLine(tester, 28, scale);
        await resize(tester, 96);
        expect(_key('shortEditorTools'), findsOneWidget);
        checkLine(tester, 28, scale);
        expect(editor.widget.focusNode.hasPrimaryFocus, isTrue);
        expect(files.writes, 0);
        expect(buffer.dirty, isTrue);
        await tap(tester, 'save');
        expect(files.data['a.txt'], draft.text);
        expect(buffer.dirty, isFalse);
        checkLine(tester, 28, scale);
        await resize(tester, 400);
        checkLine(tester, 28, scale);
        expect(_key('shortEditorTools'), findsNothing);
        expect(_key('tab.a.txt').hitTestable(), findsOneWidget);
        expect((files.reads, files.writes), (1, 1));
      },
    );
  }

  testWidgets('reduce vertical padding before moving a toolbar that fits', (
    tester,
  ) async {
    await mount(tester, 840, 2, font: 13);
    await resize(tester, 96);
    checkLine(tester, 13, 2);
    expect(_key('shortEditorTools'), findsNothing);
    expect(files.writes, 0);
  });

  testWidgets(
    'a one-line threshold and the project header switch do not remount a zoomed draft',
    (tester) async {
      await mount(tester, 840, 1.6);
      final threshold = editor.renderEditable.preferredLineHeight + 49;
      for (final height in [
        threshold - 1,
        threshold,
        threshold + 1,
        145.0,
        146.0,
        147.0,
        240.0,
        96.0,
        400.0,
      ]) {
        await resize(tester, height);
        checkLine(tester, 28, 1.6);
        expect(editor.widget.focusNode.hasPrimaryFocus, isTrue);
        if (height == threshold - 1)
          expect(_key('shortEditorTools'), findsOneWidget);
        if (height == threshold) expect(_key('shortEditorTools'), findsNothing);
        expect(files.writes, 0);
      }
    },
  );

  testWidgets(
    'compact zoom actions scroll to find and close without exiting the document',
    (tester) async {
      await mount(tester, 320, 1.6);
      await resize(tester, 96);
      expect(_key('options').hitTestable(), findsOneWidget);
      await tester.drag(_key('shortEditorTools'), const Offset(0, -90));
      await tester.pumpAndSettle();
      expect(_key('close').hitTestable(), findsOneWidget);
      await tap(tester, 'inFile');
      expect(_key('inFile.query').hitTestable(), findsOneWidget);
      await tap(tester, 'inFile.close');
      checkLine(tester, 28, 1.6);
      expect((files.reads, files.writes), (1, 0));
    },
  );

  testWidgets(
    'the side options button can reset the font and restore the top strip',
    (tester) async {
      await mount(tester, 840, 1.6);
      await resize(tester, 96);
      await tap(tester, 'options');
      expect(_key('restore'), findsOneWidget);
      await tester.ensureVisible(_key('resetSize'));
      await tester.pumpAndSettle();
      await tap(tester, 'resetSize');
      checkLine(tester, 13, 1.6);
      expect(_key('shortEditorTools'), findsNothing);
      expect(_key('restore').hitTestable(), findsOneWidget);
      expect((files.reads, files.writes), (1, 0));
    },
  );
}

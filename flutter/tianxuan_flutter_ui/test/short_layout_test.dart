import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:tianxuan_flutter_ui/tianxuan_flutter_ui.dart';

import 'support/memory_files.dart';

Finder _key(String name) => find.byKey(ValueKey('ide.' + name));

void main() {
  late MemoryFiles files;
  late WorkspaceController work;
  late EditorBuffer active;

  Future<void> mount(
    WidgetTester tester,
    double width, {
    double height = 400,
  }) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = Size(width, height);
    files = MemoryFiles();
    work = WorkspaceController(project: 'layout', files: files);
    addTearDown(() {
      work.dispose();
      tester.view.resetDevicePixelRatio();
      tester.view.resetPhysicalSize();
      tester.view.resetViewInsets();
      tester.platformDispatcher.clearTextScaleFactorTestValue();
    });
    await work.open('a.txt');
    active = work.current!;
    active.text.value = const TextEditingValue(
      text: 'unsaved',
      selection: TextSelection(baseOffset: 1, extentOffset: 4),
    );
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

  Future<void> visible(WidgetTester tester, double height) async {
    tester.view.viewInsets = FakeViewPadding(bottom: 400 - height);
    await tester.pumpAndSettle();
    expect(tester.takeException(), isNull, reason: 'available height $height');
  }

  Future<void> tap(WidgetTester tester, Finder target) async {
    expect(target.hitTestable(), findsOneWidget);
    await tester.tap(target);
    await tester.pumpAndSettle();
    expect(tester.takeException(), isNull);
  }

  void unchanged() {
    expect(work.current, same(active));
    expect(active.text.text, 'unsaved');
    expect(
      active.text.selection,
      const TextSelection(baseOffset: 1, extentOffset: 4),
    );
    expect(active.dirty, isTrue);
    expect(files.writes, 0);
    expect(files.reads, 1);
  }

  for (final width in [320, 600, 840, 960, 1280]) {
    testWidgets(
      'UI-11: 96dp after insets still fits a text line at width $width',
      (tester) async {
        await mount(tester, width.toDouble());
        final input = tester.state<EditableTextState>(
          find.byType(EditableText),
        );
        tester.platformDispatcher.textScaleFactorTestValue = 1.6;
        await visible(tester, 96);
        expect(
          tester.getSize(_key('horizontal')).height,
          greaterThanOrEqualTo(47),
        );
        expect(
          input.renderEditable.size.height,
          greaterThanOrEqualTo(input.renderEditable.preferredLineHeight),
        );
        expect(_key('text').hitTestable(), findsOneWidget);
        expect(_key('save').hitTestable(), findsOneWidget);
        if (width >= 840)
          expect(_key('file.src').hitTestable(), findsOneWidget);
        await visible(tester, 400);
        expect(
          tester.state<EditableTextState>(find.byType(EditableText)),
          same(input),
        );
        unchanged();
      },
    );
  }

  testWidgets('short physical height works without a view inset', (
    tester,
  ) async {
    await mount(tester, 320, height: 100);
    expect(tester.getSize(_key('horizontal')).height, greaterThanOrEqualTo(47));
    await tester.enterText(_key('text'), 'edited');
    await tester.pumpAndSettle();
    await tap(tester, _key('save'));
    expect(files.data['a.txt'], 'edited');
    expect(files.writes, 1);
    expect(active.dirty, isFalse);
  });

  testWidgets('animated insets retain the editor through zero and back', (
    tester,
  ) async {
    await mount(tester, 840);
    final input = tester.state<EditableTextState>(find.byType(EditableText));
    for (final h in [
      148,
      146,
      145,
      101,
      96,
      95,
      70,
      48,
      23,
      1,
      0,
      49,
      96,
      145,
      146,
      400,
    ]) {
      await visible(tester, h.toDouble());
      expect(
        tester.state<EditableTextState>(find.byType(EditableText)),
        same(input),
      );
      if (h >= 96) {
        expect(
          tester.getSize(_key('horizontal')).height,
          greaterThanOrEqualTo(47),
        );
      }
      unchanged();
    }
  });

  testWidgets(
    'short tools still offer search, runtime and scrolling panel actions',
    (tester) async {
      await mount(tester, 320);
      await visible(tester, 96);
      await tap(tester, _key('find'));
      await tap(tester, _key('finder.close'));
      await tap(tester, _key('runtime'));
      expect(find.text('尚未收到宿主检测结果'), findsOneWidget);
      await tap(tester, _key('runtime.close'));
      await tester.drag(_key('shortTools'), const Offset(0, -350));
      await tester.pumpAndSettle();
      await tap(tester, _key('panel.terminal'));
      expect(find.text('host surface'), findsOneWidget);
      await tester.ensureVisible(_key('panel.editor'));
      await tester.pumpAndSettle();
      await tap(tester, _key('panel.editor'));
      expect(_key('text').hitTestable(), findsOneWidget);
      unchanged();
    },
  );

  testWidgets('at 960dp the editor, file tree and host surface stay split', (
    tester,
  ) async {
    await mount(tester, 960);
    await tap(tester, _key('panel.terminal'));
    final host = tester.element(find.text('host surface'));
    final editor = tester.state<EditableTextState>(find.byType(EditableText));
    for (final height in [96, 100, 145, 146, 400]) {
      await visible(tester, height.toDouble());
      expect(tester.element(find.text('host surface')), same(host));
      expect(
        tester.state<EditableTextState>(find.byType(EditableText)),
        same(editor),
      );
      if (height == 96) {
        await tester.ensureVisible(find.byTooltip('收起文件栏'));
        await tester.pumpAndSettle();
        await tap(tester, find.byTooltip('收起文件栏'));
        expect(_key('files'), findsNothing);
        await tap(tester, find.byTooltip('展开文件栏'));
        expect(tester.element(find.text('host surface')), same(host));
        expect(
          tester.state<EditableTextState>(find.byType(EditableText)),
          same(editor),
        );
      }
      expect(_key('files'), findsOneWidget);
      expect(_key('text').hitTestable(), findsOneWidget);
      unchanged();
    }
  });
}

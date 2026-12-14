import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:tianxuan_flutter_ui/tianxuan_flutter_ui.dart';

import 'support/memory_files.dart';

Finder _key(String name) => find.byKey(ValueKey('ide.' + name));

void main() {
  late MemoryFiles files;
  late WorkspaceController work;
  late EditorBuffer active;
  final body = List.generate(
    140,
    (i) => 'row ${i + 1}: ' + 'word ' * (14 + (i % 11) * 3),
  ).join('\n');
  final row = body.indexOf('row 41:');
  const selection = TextSelection(baseOffset: 14, extentOffset: 29);

  Future<void> mount(
    WidgetTester tester, {
    Size size = const Size(1280, 720),
    bool wrap = true,
  }) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = size;
    files = MemoryFiles();
    work = WorkspaceController(project: 'reflow', files: files);
    addTearDown(() {
      work.dispose();
      tester.view.resetDevicePixelRatio();
      tester.view.resetPhysicalSize();
      tester.view.resetViewInsets();
    });
    await work.open('a.txt');
    active = work.current!;
    active.text.value = TextEditingValue(text: body, selection: selection);
    if (wrap) work.toggleEditorWrap(active);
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
    expect(tester.takeException(), isNull);
  }

  EditableTextState editor(WidgetTester tester) =>
      tester.state<EditableTextState>(
        find.descendant(of: _key('text'), matching: find.byType(EditableText)),
      );

  ScrollPosition vertical(WidgetTester tester) =>
      tester.widget<TextField>(_key('text')).scrollController!.position;

  double top(WidgetTester tester, int offset) =>
      editor(tester).renderEditable
          .getLocalRectForCaret(TextPosition(offset: offset))
          .top;

  Future<void> scrollTo(WidgetTester tester, int offset) async {
    final position = vertical(tester);
    position.jumpTo(position.pixels + top(tester, offset) + 3);
    await tester.pumpAndSettle();
    expect(top(tester, offset), closeTo(-3, 1));
    expect(tester.takeException(), isNull);
  }

  TextPosition pointAtTop(WidgetTester tester) {
    final render = editor(tester).renderEditable;
    return render.getPositionForPoint(
      render.localToGlobal(const Offset(0, .1)),
    );
  }

  double y(WidgetTester tester, TextPosition point) =>
      editor(tester).renderEditable.getLocalRectForCaret(point).top;

  int visible(WidgetTester tester) {
    final render = editor(tester).renderEditable;
    final point = render.getPositionForPoint(
      render.localToGlobal(const Offset(0, 5)),
    );
    return body.substring(0, point.offset).split('\n').length;
  }

  Future<void> resize(WidgetTester tester, Size size) async {
    tester.view.physicalSize = size;
    await tester.pumpAndSettle();
    expect(tester.takeException(), isNull);
  }

  void unchanged({int reads = 1}) {
    expect(work.current, same(active));
    expect(active.text.text, body);
    expect(active.text.selection, selection);
    expect(active.savedText, 'alpha');
    expect(active.dirty, isTrue);
    expect(files.reads, reads);
    expect(files.writes, 0);
  }

  for (final path in ['rotate', 'widen', 'split', 'tree', 'no wrap']) {
    testWidgets('the same source row remains at the top: $path', (
      tester,
    ) async {
      await mount(
        tester,
        size: path == 'widen' ? const Size(720, 1280) : const Size(1280, 720),
        wrap: path != 'no wrap',
      );
      await scrollTo(tester, row);
      expect(visible(tester), 41);
      final before = vertical(tester).pixels;
      if (path == 'split' || path == 'tree') {
        await tester.tap(
          path == 'tree' ? find.byTooltip('收起文件栏') : _key('panel.terminal'),
        );
        await tester.pumpAndSettle();
      } else {
        await resize(
          tester,
          path == 'widen' ? const Size(1280, 720) : const Size(720, 1280),
        );
      }
      unchanged();
      expect(tester.takeException(), isNull);
      expect(
        visible(tester),
        41,
        reason:
            'y=$before -> ${vertical(tester).pixels}; old row now at ${top(tester, row)}',
      );
      expect(top(tester, row), closeTo(-3, 1));
    });
  }

  testWidgets('a wrapped continuation does not drift over repeated rotations', (
    tester,
  ) async {
    await mount(tester);
    await scrollTo(tester, row + 95);
    final at = pointAtTop(tester);
    final before = y(tester, at);
    final pixels = vertical(tester).pixels;
    expect(at.offset, greaterThan(row));
    expect(visible(tester), 41);
    for (var i = 0; i < 2; i++) {
      for (final size in [
        const Size(720, 1280),
        const Size(320, 720),
        const Size(1280, 720),
      ]) {
        await resize(tester, size);
        expect(y(tester, at), closeTo(before, 1));
        expect(visible(tester), 41);
        unchanged();
      }
      expect(vertical(tester).pixels, closeTo(pixels, 1));
    }
  });

  testWidgets(
    'a scroll gesture replaces the earlier reading point before a later rotation',
    (tester) async {
      await mount(tester, size: const Size(720, 1280));
      await scrollTo(tester, row);
      await tester.drag(_key('horizontal'), const Offset(0, -454));
      await tester.pumpAndSettle();
      // Only the trailing sliver of the previous paragraph is left. The
      // next paragraph's first character is actually visible.
      final line = visible(tester);
      final at = body.indexOf('row $line:');
      final before = top(tester, at);
      expect(before, inInclusiveRange(0, 5));
      expect(line, isNot(41));
      await resize(tester, const Size(1280, 720));
      expect(visible(tester), line);
      expect(top(tester, at), closeTo(before, 1));
      unchanged();
    },
  );

  testWidgets(
    'temporarily hiding a split editor at 959 keeps the reading point at 960',
    (tester) async {
      await mount(tester, size: const Size(960, 540));
      await tester.tap(_key('panel.terminal'));
      await tester.pumpAndSettle();
      await scrollTo(tester, row + 86);
      final before = vertical(tester).pixels;
      await resize(tester, const Size(959, 540));
      expect(_key('horizontal'), findsNothing);
      await resize(tester, const Size(960, 540));
      expect(visible(tester), 41);
      expect(vertical(tester).pixels, closeTo(before, 1));
      unchanged();
    },
  );

  testWidgets(
    'a temporary near-bottom clamp does not erase the requested wrapped position',
    (tester) async {
      await mount(tester, size: const Size(320, 340));
      final before = vertical(tester).maxScrollExtent - 12;
      vertical(tester).jumpTo(before);
      await tester.pumpAndSettle();
      await resize(tester, const Size(1280, 860));
      expect(
        vertical(tester).pixels,
        closeTo(vertical(tester).maxScrollExtent, 1),
      );
      await resize(tester, const Size(320, 340));
      expect(vertical(tester).pixels, closeTo(before, 1));
      unchanged();
    },
  );

  testWidgets(
    'a wrapped tab remounted after rotation retains its own document, not the active tab offset',
    (tester) async {
      await mount(tester);
      await scrollTo(tester, row);
      await work.open('b.txt');
      final other = work.current!;
      other.text.value = TextEditingValue(text: body, selection: selection);
      work.toggleEditorWrap(other);
      await tester.pumpAndSettle();
      expect(vertical(tester).pixels, 0);
      await scrollTo(tester, body.indexOf('row 68:'));
      await resize(tester, const Size(720, 1280));
      work.select(active);
      await tester.pumpAndSettle();
      expect(visible(tester), 41);
      expect(top(tester, row), closeTo(-3, 1));
      unchanged(reads: 2);
      work.select(other);
      await tester.pumpAndSettle();
      expect(visible(tester), 68);
      expect(files.reads, 2);
      expect(files.writes, 0);
    },
  );

  testWidgets(
    'selection-only updates do not move the reading point to the offscreen caret',
    (tester) async {
      await mount(tester);
      await scrollTo(tester, row);
      const elsewhere = TextSelection(baseOffset: 5, extentOffset: 13);
      active.text.selection = elsewhere;
      await tester.pumpAndSettle();
      expect(visible(tester), 41);
      await resize(tester, const Size(720, 1280));
      expect(visible(tester), 41);
      expect(top(tester, row), closeTo(-3, 1));
      expect(active.text.selection, elsewhere);
      expect(files.writes, 0);
    },
  );

  testWidgets(
    'a newly reopened buffer never inherits a wrapped bookmark from its old path',
    (tester) async {
      await mount(tester);
      await scrollTo(tester, row);
      expect(work.close(active, discard: true), isTrue);
      files.data['a.txt'] = body;
      await work.open('a.txt');
      final reopened = work.current!;
      work.toggleEditorWrap(reopened);
      await tester.pumpAndSettle();
      await resize(tester, const Size(720, 1280));
      expect(reopened, isNot(same(active)));
      expect(reopened.dirty, isFalse);
      expect(visible(tester), 1);
      expect(vertical(tester).pixels, 0);
      expect(files.reads, 2);
      expect(files.writes, 0);
    },
  );

  testWidgets(
    'a shortened draft invalidates old wrap coordinates even if the exact text comes back',
    (tester) async {
      await mount(tester);
      await scrollTo(tester, row);
      active.text.text = 'short';
      await tester.pumpAndSettle();
      expect(vertical(tester).pixels, 0);
      active.text.value = TextEditingValue(text: body, selection: selection);
      await tester.pumpAndSettle();
      await resize(tester, const Size(720, 1280));
      expect(visible(tester), 1);
      expect(vertical(tester).pixels, 0);
      unchanged();
    },
  );

  testWidgets(
    'a live search result wins over an old reading anchor after reflow',
    (tester) async {
      await mount(tester);
      await scrollTo(tester, row);
      await tester.tap(_key('inFile'));
      await tester.pumpAndSettle();
      await tester.enterText(_key('inFile.query'), 'row 91:');
      await tester.pumpAndSettle();
      await resize(tester, const Size(720, 1280));
      final hit = body.indexOf('row 91:');
      final render = editor(tester).renderEditable;
      final caret = render.getLocalRectForCaret(TextPosition(offset: hit));
      expect(
        tester
            .getRect(_key('horizontal'))
            .contains(render.localToGlobal(caret.center)),
        isTrue,
      );
      unchanged();
    },
  );

  testWidgets(
    'a focused editor keeps its selection while reading elsewhere after rotation',
    (tester) async {
      await mount(tester);
      await tester.showKeyboard(_key('text'));
      await tester.pumpAndSettle();
      final field = tester.widget<TextField>(_key('text'));
      final before = active.text.value;
      expect(field.focusNode!.hasPrimaryFocus, isTrue);
      await scrollTo(tester, row);
      await resize(tester, const Size(720, 1280));
      expect(visible(tester), 41);
      expect(top(tester, row), closeTo(-3, 1));
      expect(
        tester.widget<TextField>(_key('text')).focusNode,
        same(field.focusNode),
      );
      expect(field.focusNode!.hasPrimaryFocus, isTrue);
      expect(active.text.value, before);
      unchanged();
    },
  );

  testWidgets(
    'an edit followed by a settled frame uses the freshly painted source',
    (tester) async {
      await mount(tester);
      await scrollTo(tester, row);
      final updated = TextEditingValue(text: body + 'x', selection: selection);
      active.text.value = updated;
      await tester.pumpAndSettle();
      expect(visible(tester), 41);
      await resize(tester, const Size(720, 1280));
      expect(visible(tester), 41);
      expect(top(tester, row), closeTo(-3, 1));
      expect(active.text.value, updated);
      expect(files.writes, 0);
    },
  );

  testWidgets(
    'a final old scroll event cannot reuse coordinates after the draft shrinks',
    (tester) async {
      await mount(tester);
      await scrollTo(tester, row);
      final position = vertical(tester);
      active.text.text = 'short';
      position.jumpTo(position.pixels + 31);
      await resize(tester, const Size(720, 1280));
      expect(active.text.text, 'short');
      expect(vertical(tester).pixels, 0);
      active.text.value = TextEditingValue(text: body, selection: selection);
      await tester.pumpAndSettle();
      await resize(tester, const Size(1280, 720));
      expect(vertical(tester).pixels, 0);
      unchanged();
    },
  );

  testWidgets(
    'turning wrap on after a scroll anchors what is visible in wrapped mode',
    (tester) async {
      await mount(tester, wrap: false);
      await scrollTo(tester, row);
      work.toggleEditorWrap(active);
      await tester.pumpAndSettle();
      final line = visible(tester);
      final at = pointAtTop(tester);
      final before = y(tester, at);
      await resize(tester, const Size(720, 1280));
      expect(visible(tester), line);
      expect(y(tester, at), closeTo(before, 1));
      unchanged();
    },
  );

  testWidgets(
    'mixed CJK, emoji, CRLF and empty lines retain the same source offset',
    (tester) async {
      await mount(tester);
      final mixed = List.generate(
        100,
        (i) => i % 4 == 0 ? '' : '段落 $i：' + '字形 🧩 abc ' * 14,
      ).join('\r\n');
      final marker = mixed.indexOf('段落 41：');
      final value = TextEditingValue(
        text: mixed,
        selection: const TextSelection.collapsed(offset: 2),
      );
      active.text.value = value;
      await tester.pumpAndSettle();
      await scrollTo(tester, marker);
      await resize(tester, const Size(720, 1280));
      expect(top(tester, marker), closeTo(-3, 1));
      expect(active.text.value, value);
      expect(files.reads, 1);
      expect(files.writes, 0);
      expect(active.dirty, isTrue);
    },
  );

  testWidgets(
    'fractional scaling preserves the reading point across a logical rotation',
    (tester) async {
      await mount(tester);
      const density = 2.5;
      addTearDown(tester.platformDispatcher.clearTextScaleFactorTestValue);
      tester.view.devicePixelRatio = density;
      tester.platformDispatcher.textScaleFactorTestValue = 1.35;
      await resize(tester, const Size(1280, 720) * density);
      await scrollTo(tester, row);
      final before = top(tester, row);
      expect(visible(tester), 41);
      await resize(tester, const Size(720, 1280) * density);
      expect(visible(tester), 41);
      expect(top(tester, row), closeTo(before, 1));
      await resize(tester, const Size(1280, 720) * density);
      expect(top(tester, row), closeTo(before, 1));
      unchanged();
    },
  );
}

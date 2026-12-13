import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:tianxuan_flutter_ui/tianxuan_flutter_ui.dart';

import 'support/memory_files.dart';

Finder _key(String name) => find.byKey(ValueKey('ide.' + name));

void main() {
  testWidgets(
    'menu and pinch zoom keep a full editing line in 96dp with 1.6x text',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(840, 400);
      tester.platformDispatcher.textScaleFactorTestValue = 1.6;
      final files = MemoryFiles()..delayLists = true;
      files.data['README.md'] =
          '# 天玄 IDE 迁移预览\n\n在这一份隔离的示例里编辑、保存、重新打开文件。不会修改现有天玄。\n';
      final work = WorkspaceController(project: '示例工作区', files: files);
      addTearDown(() {
        work.dispose();
        tester.view.resetViewInsets();
        tester.view.resetPhysicalSize();
        tester.view.resetDevicePixelRatio();
        tester.platformDispatcher.clearTextScaleFactorTestValue();
      });
      // Model the preview's enclosing Scaffold. The 304dp simulated IME
      // supersedes the synthetic footer, rather than subtracting it twice.
      await tester.pumpWidget(
        MaterialApp(
          home: Scaffold(
            body: SafeArea(
              child: IdeShell(
                controller: work,
                surfaces: IdeSurfaces(chat: (_, _) => const SizedBox.shrink()),
              ),
            ),
            bottomNavigationBar: const SizedBox(height: 48),
          ),
        ),
      );
      files.lists.single.complete(
        DirectorySnapshot(const [
          WorkspaceEntry('src', isDirectory: true),
          WorkspaceEntry('README.md'),
        ]),
      );
      await tester.pumpAndSettle();

      Future<void> press(String name) async {
        expect(_key(name).hitTestable(), findsOneWidget);
        await tester.tap(_key(name));
        await tester.pumpAndSettle();
      }

      await press('file.README.md');
      final buffer = work.current!;
      expect(buffer.font, 13);
      await press('options');
      await press('larger');
      expect(buffer.font, 14);

      final center = tester.getCenter(_key('text'));
      final first = await tester.startGesture(
        center - const Offset(30, 0),
        pointer: 11,
      );
      final second = await tester.startGesture(
        center + const Offset(30, 0),
        pointer: 12,
      );
      await second.moveTo(center + const Offset(90, 0));
      await tester.pump();
      await first.up();
      await second.up();
      await tester.pumpAndSettle();
      expect(buffer.font, closeTo(28, .01));
      expect(buffer.dirty, isFalse);
      await tester.enterText(_key('text'), 'A');
      await tester.pumpAndSettle();
      final before = buffer.text.value;
      final editor = tester.state<EditableTextState>(find.byType(EditableText));
      final render = editor.renderEditable;
      expect(
        render.size.height,
        greaterThanOrEqualTo(render.preferredLineHeight),
      );
      tester.view.viewInsets = const FakeViewPadding(bottom: 304);
      await tester.pumpAndSettle();
      expect(tester.takeException(), isNull);
      expect(tester.getSize(find.byType(IdeShell)).height, 96);
      expect(
        tester.state<EditableTextState>(find.byType(EditableText)),
        same(editor),
      );
      expect(editor.widget.focusNode.hasPrimaryFocus, isTrue);
      expect(_key('text').hitTestable(), findsOneWidget);
      expect(work.current, same(buffer));
      expect(buffer.text.value, before);
      expect(buffer.font, closeTo(28, .01));
      expect(files.reads, 1);
      expect(files.writes, 0);
      final box = render
          .getBoxesForSelection(
            const TextSelection(baseOffset: 0, extentOffset: 1),
          )
          .single
          .toRect();
      final height = render.size.height;
      expect(
        (
          height >= render.preferredLineHeight,
          box.top >= 0 && box.bottom <= height,
        ),
        (true, true),
        reason:
            'viewport=$height; line=${render.preferredLineHeight}; '
            'A=$box; clip=${render.clipBehavior}; '
            'outer=${tester.getSize(_key('horizontal')).height}',
      );
    },
  );
}

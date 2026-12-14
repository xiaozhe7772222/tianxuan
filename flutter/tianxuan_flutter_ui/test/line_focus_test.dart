import 'package:flutter/services.dart' show LogicalKeyboardKey;
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:tianxuan_flutter_ui/tianxuan_flutter_ui.dart';

import 'support/memory_files.dart';

Finder _key(String name) => find.byKey(ValueKey('ide.' + name));

void main() {
  testWidgets(
    'retiring Go to Line must not hand focus and Ctrl+S to another dirty tab',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(1080, 720);
      final files = MemoryFiles();
      final work = WorkspaceController(project: 'desk', files: files);
      addTearDown(() {
        work.dispose();
        tester.view.resetPhysicalSize();
        tester.view.resetDevicePixelRatio();
      });
      await work.open('a.txt');
      final a = work.current!;
      a.text.value = const TextEditingValue(
        text: 'draft A\nsecond line',
        selection: TextSelection.collapsed(offset: 3),
      );
      await work.open('b.txt');
      final b = work.current!;
      b.text.value = const TextEditingValue(
        text: 'draft B\nother line',
        selection: TextSelection.collapsed(offset: 2),
      );
      final before = b.text.value;
      work.select(a);
      await tester.pumpWidget(MaterialApp(home: IdeShell(controller: work)));
      await tester.pumpAndSettle();
      await tester.showKeyboard(_key('text'));
      await tester.pumpAndSettle();

      Future<void> shortcut(LogicalKeyboardKey key) async {
        await tester.sendKeyDownEvent(LogicalKeyboardKey.controlLeft);
        await tester.sendKeyEvent(key);
        await tester.sendKeyUpEvent(LogicalKeyboardKey.controlLeft);
        await tester.pumpAndSettle();
      }

      bool focused(String field) => tester
          .widget<EditableText>(
            find.descendant(
              of: _key(field),
              matching: find.byType(EditableText),
            ),
          )
          .focusNode
          .hasPrimaryFocus;

      expect(focused('text'), isTrue);
      expect(a.dirty && b.dirty, isTrue);
      await shortcut(LogicalKeyboardKey.keyG);
      await tester.enterText(_key('line.input'), '2');
      await tester.pumpAndSettle();
      expect(focused('line.input'), isTrue);
      expect(focused('text'), isFalse);

      // The host switches tabs. No confirmation, Escape or tap in B.
      work.select(b);
      await tester.pumpAndSettle();
      expect(_key('line.input'), findsNothing);
      expect(work.current, same(b));
      expect(files.writes, 0);
      final transferred = focused('text');
      await shortcut(LogicalKeyboardKey.keyS);
      expect(
        (transferred, files.writes, files.data['a.txt'], files.data['b.txt']),
        (false, 0, 'alpha', 'beta'),
      );
      expect(a.text.selection.extentOffset, 3);
      expect(b.text.value, before);
      expect(a.dirty && b.dirty, isTrue);
      expect(tester.testTextInput.isVisible, isFalse);
      // An explicit focus on B should still make its own shortcut work.
      await tester.showKeyboard(_key('text'));
      await tester.pumpAndSettle();
      await shortcut(LogicalKeyboardKey.keyS);
      expect(files.data['b.txt'], before.text);
      expect(files.writes, 1);
      expect(files.reads, 2);
      expect(a.dirty, isTrue);
      expect(tester.takeException(), isNull);
    },
  );
}

import 'package:flutter/services.dart' show LogicalKeyboardKey, SystemChannels;
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:tianxuan_flutter_ui/tianxuan_flutter_ui.dart';

import 'support/memory_files.dart';

Finder _key(String name) => find.byKey(ValueKey('ide.' + name));

bool _focused(Finder target) {
  final focus = FocusManager.instance.primaryFocus?.context;
  if (focus == null || target.evaluate().isEmpty) return false;
  final root = target.evaluate().single;
  var found = identical(focus, root);
  focus.visitAncestorElements((element) {
    found = found || identical(element, root);
    return !found;
  });
  return found;
}

class _OnPop extends NavigatorObserver {
  VoidCallback? callback;
  @override
  void didPop(Route<dynamic> route, Route<dynamic>? previousRoute) {
    super.didPop(route, previousRoute);
    final action = callback;
    callback = null;
    action?.call();
  }
}

void main() {
  late WorkspaceController work;
  late MemoryFiles files;
  late EditorBuffer a;
  late EditorBuffer b;
  late List<Object?> copied;
  late _OnPop observer;
  const body = 'fun one()\r\n🧩\n';

  Future<void> mount(WidgetTester tester, {double width = 960}) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = Size(width, 720);
    final messenger = tester.binding.defaultBinaryMessenger;
    copied = [];
    // No platform calls are forwarded; the test cannot use a real clipboard.
    messenger.setMockMethodCallHandler(SystemChannels.platform, (call) async {
      if (call.method == 'Clipboard.setData') copied.add(call.arguments);
      return null;
    });
    observer = _OnPop();
    files = MemoryFiles();
    work = WorkspaceController(project: 'desk', files: files);
    addTearDown(() {
      messenger.setMockMethodCallHandler(SystemChannels.platform, null);
      work.dispose();
      tester.view.resetDevicePixelRatio();
      tester.view.resetPhysicalSize();
    });
    await work.open('a.txt');
    a = work.current!
      ..text.value = const TextEditingValue(
        text: body,
        selection: TextSelection(baseOffset: 3, extentOffset: 1),
      );
    await work.open('b.txt');
    b = work.current!..text.text = 'other draft';
    work.select(a);
    await tester.pumpWidget(
      MaterialApp(
        navigatorObservers: [observer],
        home: IdeShell(controller: work),
      ),
    );
    await tester.pumpAndSettle();
  }

  Future<void> tap(WidgetTester tester, String name) async {
    final entry = _key(name);
    expect(entry, findsOneWidget);
    await tester.ensureVisible(entry);
    await tester.pumpAndSettle();
    expect(entry.hitTestable(), findsOneWidget);
    await tester.tap(entry);
    await tester.pumpAndSettle();
    expect(tester.takeException(), isNull);
  }

  Future<void> key(WidgetTester tester, LogicalKeyboardKey key) async {
    await tester.sendKeyEvent(key);
    await tester.pumpAndSettle();
    expect(tester.takeException(), isNull);
  }

  Future<void> tabTo(WidgetTester tester, String name) async {
    final target = _key(name);
    for (var i = 0; i < 26 && !_focused(target); i++) {
      await key(tester, LogicalKeyboardKey.tab);
    }
    expect(_focused(target), isTrue, reason: name + ' not reachable by Tab');
  }

  VoidCallback captured(WidgetTester tester, String name) =>
      tester.widget<PopupMenuItem<void>>(_key(name)).onTap!;

  void inactive() {
    expect(b.text.text, 'other draft');
    expect(b.wrap, isFalse);
    expect(b.font, EditorBuffer.defaultFont);
    expect(files.writes, 0);
  }

  testWidgets(
    'normal touch actions, mock copy, line jump and selection stay on A',
    (tester) async {
      await mount(tester, width: 320);
      final before = a.text.value;
      for (final (name, size) in [
        ('larger', 14),
        ('larger', 15),
        ('smaller', 14),
        ('resetSize', 13),
      ]) {
        await tap(tester, 'options');
        await tap(tester, name);
        expect(a.font, size);
      }
      await tap(tester, 'options');
      await tap(tester, 'wrap');
      expect(a.wrap, isTrue);
      await tap(tester, 'options');
      await tap(tester, 'copy.menu');
      expect(copied, [
        {'text': body},
      ]);
      expect(a.text.value, before);
      await tap(tester, 'options');
      await tap(tester, 'line.menu');
      expect(_key('line.input'), findsOneWidget);
      await tester.enterText(_key('line.input'), '2');
      await tap(tester, 'line.go');
      expect(
        a.text.selection,
        TextSelection.collapsed(offset: body.indexOf('🧩')),
      );
      expect(a.text.text, body);
      expect(work.current, same(a));
      inactive();
    },
  );

  testWidgets(
    'Tab, Enter, space and Escape reach, apply or cancel the visible menu',
    (tester) async {
      await mount(tester, width: 390);
      final before = a.text.value;
      await tabTo(tester, 'options');
      await key(tester, LogicalKeyboardKey.enter);
      await tabTo(tester, 'wrap');
      await key(tester, LogicalKeyboardKey.enter);
      expect(a.wrap, isTrue);
      expect(_key('wrap'), findsNothing);
      await tabTo(tester, 'options');
      await key(tester, LogicalKeyboardKey.space);
      await tabTo(tester, 'larger');
      await key(tester, LogicalKeyboardKey.enter);
      expect(a.font, 14);
      await tabTo(tester, 'options');
      await key(tester, LogicalKeyboardKey.enter);
      await tabTo(tester, 'copy.menu');
      await key(tester, LogicalKeyboardKey.escape);
      expect(_key('wrap'), findsNothing);
      expect(copied, isEmpty);
      expect(a.text.value, before);
      inactive();
    },
  );

  testWidgets(
    'cancelled and consumed callbacks cannot be reused against a new menu',
    (tester) async {
      await mount(tester);
      await tap(tester, 'options');
      final old = captured(tester, 'copy.menu');
      await tester.binding.handlePopRoute();
      await tester.pumpAndSettle();
      await tap(tester, 'options');
      final current = captured(tester, 'copy.menu');
      old();
      await tester.pumpAndSettle();
      expect(copied, isEmpty);
      expect(_key('wrap'), findsOneWidget);
      await tap(tester, 'copy.menu');
      current();
      expect(copied, [
        {'text': body},
      ]);
      inactive();
    },
  );

  testWidgets(
    'draft change then undo revokes every old action, even if input text now agrees',
    (tester) async {
      await mount(tester, width: 320);
      await tap(tester, 'options');
      final old = [
        for (final action in [
          'wrap',
          'larger',
          'smaller',
          'resetSize',
          'copy.menu',
          'line.menu',
          'restore',
        ])
          captured(tester, action),
      ];
      final previous = a.text.value;
      a.text.text = 'unreviewed replacement';
      a.text.value = previous;
      for (final callback in old) {
        callback();
      }
      await tester.pumpAndSettle();
      expect(_key('wrap'), findsNothing);
      expect(_key('line.input'), findsNothing);
      expect(_key('restore.confirm'), findsNothing);
      expect(copied, isEmpty);
      expect(a.text.value, previous);
      expect(a.wrap, isFalse);
      expect(a.font, 13);
      inactive();
    },
  );

  testWidgets(
    'selection, same-source refresh and resizing do not invalidate an open action',
    (tester) async {
      await mount(tester);
      await tap(tester, 'options');
      a.text.selection = const TextSelection.collapsed(offset: 1);
      await work.refresh();
      tester.view.physicalSize = const Size(600, 720);
      await tester.pumpAndSettle();
      await tap(tester, 'copy.menu');
      expect(copied, [
        {'text': body},
      ]);
      expect(a.text.selection.baseOffset, 1);
      inactive();
    },
  );

  testWidgets(
    'closing then reopening an identical path never redirects a captured copy',
    (tester) async {
      await mount(tester);
      await tap(tester, 'options');
      final stale = captured(tester, 'copy.menu');
      expect(work.close(a, discard: true), isTrue);
      await work.open('a.txt');
      final replacement = work.current!..text.text = body;
      await tester.pumpAndSettle();
      expect(_key('wrap'), findsNothing);
      stale();
      expect(copied, isEmpty);
      expect(replacement, isNot(same(a)));
      expect(replacement.text.text, body);
      await tap(tester, 'options');
      await tap(tester, 'copy.menu');
      expect(copied, [
        {'text': body},
      ]);
      inactive();
    },
  );

  testWidgets(
    'a synchronous tab switch inside Navigator.pop prevents a stale selection',
    (tester) async {
      await mount(tester);
      await tap(tester, 'options');
      observer.callback = () {
        work.select(b);
        work.select(a);
      };
      await tap(tester, 'copy.menu');
      expect(observer.callback, isNull);
      expect(copied, isEmpty);
      expect(work.current, same(a));
      inactive();
    },
  );

  testWidgets(
    'retiring a menu below a newer modal does not pop the top route',
    (tester) async {
      await mount(tester);
      await tap(tester, 'options');
      final stale = captured(tester, 'larger');
      final dialog = showDialog<void>(
        context: tester.element(_key('wrap')),
        builder: (_) => const Dialog(child: Text('newer dialog')),
      );
      await tester.pumpAndSettle();
      work.select(b);
      await tester.pumpAndSettle();
      expect(
        find.byKey(const ValueKey('ide.wrap'), skipOffstage: false),
        findsNothing,
      );
      expect(find.text('newer dialog'), findsOneWidget);
      stale();
      await tester.binding.handlePopRoute();
      await tester.pumpAndSettle();
      await dialog;
      expect(a.font, 13);
      expect(work.current, same(b));
      expect(tester.takeException(), isNull);
      inactive();
    },
  );

  testWidgets(
    'a project replaced before the first menu frame cannot leave a live status listener',
    (tester) async {
      await mount(tester);
      final replacement = WorkspaceController(
        project: work.project,
        files: MemoryFiles(),
      );
      addTearDown(replacement.dispose);
      await replacement.open('a.txt');
      await tester.tap(_key('options'));
      await tester.pumpWidget(
        MaterialApp(
          navigatorObservers: [observer],
          home: IdeShell(controller: replacement),
        ),
      );
      await tester.pumpAndSettle();
      expect(
        find.byKey(const ValueKey('ide.wrap'), skipOffstage: false),
        findsNothing,
      );
      expect(tester.takeException(), isNull);
      expect(copied, isEmpty);
      expect(replacement.current!.text.text, 'alpha');
      inactive();
    },
  );
}

import 'dart:io' show Platform;

import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:tianxuan_flutter_ui/tianxuan_flutter_ui.dart';
import 'package:tianxuan_rewrite/session_budget.dart';
import 'package:tianxuan_rewrite/session_budget_panel.dart';

const _example = (window: 16384, ratio: 90, reserve: BudgetReserve.chat);

SessionBudget _reply(BudgetInput input, int code) => SessionBudget.check(
  input,
  version: () => 1,
  lookup: () =>
      (_, _, _) => code,
);

Finder _key(String name) => find.byKey(ValueKey('preview.budget.$name'));

VoidCallback? _action(WidgetTester tester) =>
    tester.widget<FilledButton>(_key('run')).onPressed;

TextEditingController _field(WidgetTester tester, String name) =>
    tester.widget<TextField>(_key(name)).controller!;

Widget _panel(SessionBudget Function(BudgetInput) run, {bool visible = true}) =>
    MaterialApp(
      home: Scaffold(
        body: SessionBudgetPanel.withRunner(run, visible: visible),
      ),
    );

Future<void> _tap(WidgetTester tester, String name) async {
  await tester.ensureVisible(_key(name));
  await tester.pumpAndSettle();
  await tester.tap(_key(name));
  await tester.pumpAndSettle();
}

final class _Memory implements WorkspaceFiles {
  int lists = 0;
  int opens = 0;

  @override
  Future<DirectorySnapshot> list(String project, String directory) async {
    lists++;
    return DirectorySnapshot(const []);
  }

  @override
  Future<WorkspaceDocument> open(String project, String relativePath) async {
    opens++;
    throw WorkspaceFault.denied;
  }
}

void main() {
  setUp(() {
    TestWidgetsFlutterBinding.ensureInitialized()
        .handleAppLifecycleStateChanged(AppLifecycleState.resumed);
  });

  test('strict ASCII decimals: no truncation, signs, suffixes or coercion', () {
    for (final reserve in BudgetReserve.values) {
      for (final w in [4000, 4001, 16384, 1999999, 2000000]) {
        for (final r in [10, 11, 90, 99, 100]) {
          expect(SessionBudget.parse('$w', '$r', reserve), (
            window: w,
            ratio: r,
            reserve: reserve,
          ));
        }
      }
      for (final w in [
        '',
        '0',
        '3999',
        '2000001',
        '04000',
        '+4000',
        '-4000',
        '4000.0',
        '4e3',
        '0xfa0',
        '4_000',
        '４０００',
        '4 000',
        '4000 ',
        ' 4000',
        '4000\n',
        '40\n00',
        '4000\u0000',
        '4000\u200b',
        '4294971296',
        '9' * 10000,
      ]) {
        expect(SessionBudget.parse(w, '90', reserve), isNull);
      }
      for (final r in [
        '',
        '0',
        '9',
        '101',
        '090',
        '+90',
        '-10',
        '90%',
        '90\n',
        '9e1',
        ' 90',
        '９０',
      ]) {
        expect(SessionBudget.parse('4000', r, reserve), isNull);
      }
    }
  });

  test('reject before lookup, including wraparound aliases on both inputs', () {
    var versions = 0;
    var lookups = 0;
    for (final (window, ratio) in [
      (-1, 90),
      (3999, 90),
      (2000001, 90),
      (0x100000000 + 4000, 90),
      (4000, -1),
      (4000, 9),
      (4000, 101),
      (4000, 0x100000000 + 90),
    ]) {
      final input = (window: window, ratio: ratio, reserve: BudgetReserve.chat);
      final report = SessionBudget.check(
        input,
        version: () => ++versions,
        lookup: () {
          lookups++;
          return null;
        },
      );
      expect(report.issue, BudgetIssue.invalid);
      expect(report.allowance, isNull);
      expect(SessionBudget.android(input).issue, BudgetIssue.invalid);
    }
    expect((versions, lookups), (0, 0));
    if (!Platform.isAndroid) {
      expect(SessionBudget.android(_example).issue, BudgetIssue.unavailable);
    }
  });

  test('version, absent optional symbol and call failures are distinct', () {
    var lookups = 0;
    for (final version in <int Function()>[
      () => -1,
      () => 0,
      () => 2,
      () => throw StateError('bad version'),
    ]) {
      final report = SessionBudget.check(
        _example,
        version: version,
        lookup: () {
          lookups++;
          return null;
        },
      );
      expect(report.issue, BudgetIssue.incompatible);
      expect(report.allowance, isNull);
    }
    expect(lookups, 0);
    for (final lookup in <BudgetCall? Function()>[
      () => null,
      () => throw ArgumentError('missing'),
    ]) {
      final report = SessionBudget.check(
        _example,
        version: () => 1,
        lookup: lookup,
      );
      expect(report.issue, BudgetIssue.missing);
      expect(report.allowance, isNull);
    }
    final failed = SessionBudget.check(
      _example,
      version: () => 1,
      lookup: () =>
          (_, _, _) => throw StateError('failed'),
    );
    expect(failed.issue, BudgetIssue.failed);
    expect(failed.allowance, isNull);
  });

  test(
    'only the biased interval carries signed values, never the raw sentinels',
    () {
      for (final (wire, expected) in [
        (16762724, -14492),
        (16777214, -2),
        (16777215, -1),
        (16777216, 0),
        (16777217, 1),
        (18769024, 1991808),
      ]) {
        final report = _reply(_example, wire);
        expect(report.issue, isNull);
        expect(report.allowance, expected);
      }
      for (final wire in [
        -2147483648,
        -3,
        -2,
        -1,
        0,
        1,
        101,
        16762723,
        18769025,
        2147483647,
        0x101000000,
      ]) {
        final report = _reply(_example, wire);
        expect(report.allowance, isNull);
        expect(report.issue, switch (wire) {
          -1 => BudgetIssue.rejected,
          -2 => BudgetIssue.failed,
          _ => BudgetIssue.unexpected,
        });
      }
    },
  );

  testWidgets(
    'each explicit tap forwards only the current scalars; edits clear the result',
    (tester) async {
      final calls = <(int, int, int)>[];
      SessionBudget run(BudgetInput input) => SessionBudget.check(
        input,
        version: () => 1,
        lookup: () => (w, r, p) {
          calls.add((w, r, p));
          return switch ((w, r, p)) {
            (16384, 90, 0) => 16783769,
            (16384, 90, 1) => 16777069,
            (16384, 91, 1) => 16777233,
            (14892, 100, 1) => 16777216,
            _ => -1,
          };
        },
      );
      await tester.pumpWidget(_panel(run));
      expect(calls, isEmpty);
      expect(_key('report'), findsNothing);
      expect(find.textContaining('不读取或发送对话'), findsOneWidget);
      expect(find.textContaining('不是服务商限额或实际用量'), findsOneWidget);
      await _tap(tester, 'run');
      expect(find.text('预计可留给历史：6553 tokens'), findsOneWidget);
      await tester.pumpWidget(_panel(run));
      expect(calls, [(16384, 90, 0)]);
      expect(find.text('预计可留给历史：6553 tokens'), findsOneWidget);
      await _tap(tester, 'protocol');
      expect(find.textContaining('另为工具协议预留 6700 tokens'), findsOneWidget);
      expect(_key('report'), findsNothing);
      expect(calls, hasLength(1));
      await _tap(tester, 'run');
      expect(find.text('预留超出预算：147 tokens'), findsOneWidget);
      await tester.enterText(_key('ratio'), '91');
      await tester.pump();
      expect(_key('report'), findsNothing);
      await _tap(tester, 'run');
      expect(find.text('预计可留给历史：17 tokens'), findsOneWidget);
      await tester.enterText(_key('window'), '14892');
      await tester.enterText(_key('ratio'), '100');
      await tester.pump();
      expect(_key('report'), findsNothing);
      await _tap(tester, 'run');
      expect(find.text('预计可留给历史：0 tokens'), findsOneWidget);
      expect(calls, [
        (16384, 90, 0),
        (16384, 90, 1),
        (16384, 91, 1),
        (14892, 100, 1),
      ]);
    },
  );

  testWidgets(
    'invalid edits and IME composition cannot dispatch; stale taps never replay',
    (tester) async {
      var count = 0;
      SessionBudget run(BudgetInput input) {
        count++;
        return _reply(input, 16777216);
      }

      await tester.pumpWidget(_panel(run));
      final first = _action(tester)!;
      final field = _field(tester, 'window');
      for (final value in ['+4000', '40\n00', '4000 ', '04000', '2000001']) {
        await tester.enterText(_key('window'), value);
        await tester.pump();
        expect(field.text, value);
        expect(_action(tester), isNull);
        expect(find.text(BudgetIssue.invalid.message), findsOneWidget);
      }
      field.value = const TextEditingValue(
        text: '16384',
        composing: TextRange(start: 0, end: 5),
      );
      await tester.pump();
      expect(_action(tester), isNull);
      field.clearComposing();
      await tester.pump();
      first();
      await tester.pumpAndSettle();
      expect(count, 0);
      final second = _action(tester)!;
      second();
      field.text = '8192';
      field.text = '16384';
      await tester.pumpAndSettle();
      expect(count, 0);
      expect(_key('report'), findsNothing);
      final live = _action(tester)!;
      live();
      live();
      await tester.pumpAndSettle();
      live();
      await tester.pumpAndSettle();
      expect(count, 1);
      field.selection = const TextSelection.collapsed(offset: 1);
      await tester.pump();
      expect(_key('report'), findsOneWidget);
      field.value = field.value.copyWith(
        composing: const TextRange(start: 0, end: 5),
      );
      await tester.pump();
      expect(find.text('预计可留给历史：0 tokens'), findsNothing);
      expect(find.text(BudgetIssue.invalid.message), findsOneWidget);
      expect(_action(tester), isNull);
    },
  );

  testWidgets(
    'a hidden, replaced or disposed pane retires same-frame requests',
    (tester) async {
      var count = 0;
      SessionBudget run(BudgetInput input) {
        count++;
        return _reply(input, 16777216);
      }

      SessionBudget other(BudgetInput input) {
        count++;
        return _reply(input, 16777217);
      }

      await tester.pumpWidget(_panel(run));
      final stale = _action(tester)!;
      stale();
      await tester.pumpWidget(_panel(run, visible: false));
      expect(_action(tester), isNull);
      await tester.pumpWidget(_panel(run));
      stale();
      _action(tester)!();
      await tester.pumpWidget(_panel(other));
      expect(count, 0);
      expect(_key('report'), findsNothing);
      await _tap(tester, 'run');
      expect(count, 1);
      expect(find.text('预计可留给历史：1 tokens'), findsOneWidget);
      await tester.pumpWidget(_panel(other, visible: false));
      await tester.pumpWidget(_panel(other));
      expect(_key('report'), findsNothing);
      final disposed = _action(tester)!;
      disposed();
      await tester.pumpWidget(const SizedBox.shrink());
      disposed();
      await tester.pump();
      expect(tester.takeException(), isNull);
      expect(count, 1);
    },
  );

  testWidgets(
    'background and covered routes cancel without retry or disclosure',
    (tester) async {
      var count = 0;
      SessionBudget run(BudgetInput input) {
        count++;
        return _reply(input, 16777216);
      }

      await tester.pumpWidget(_panel(run));
      final stale = _action(tester)!;
      stale();
      for (final state in [
        AppLifecycleState.inactive,
        AppLifecycleState.hidden,
        AppLifecycleState.paused,
        AppLifecycleState.hidden,
        AppLifecycleState.inactive,
        AppLifecycleState.resumed,
      ]) {
        tester.binding.handleAppLifecycleStateChanged(state);
      }
      await tester.pumpAndSettle();
      stale();
      expect(count, 0);

      final nav = Navigator.of(tester.element(_key('run')));
      final beforePush = _action(tester)!;
      beforePush();
      final covered = nav.push<void>(
        MaterialPageRoute(builder: (_) => const Scaffold(body: Text('覆盖'))),
      );
      await tester.pumpAndSettle();
      beforePush();
      expect(count, 0);
      nav.pop();
      await tester.pumpAndSettle();
      await covered;
      beforePush();
      await tester.pumpAndSettle();
      expect(count, 0);
      expect(_key('report'), findsNothing);
      await _tap(tester, 'run');
      expect(count, 1);
      expect(_key('report'), findsOneWidget);
      tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.inactive);
      await tester.pump();
      expect(_action(tester), isNull);
      expect(_key('report'), findsNothing);
      tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.resumed);
      await tester.pumpAndSettle();
      expect(count, 1);
    },
  );

  testWidgets(
    'no dispatch before foreground; an edit during a call revokes its result',
    (tester) async {
      tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.inactive);
      var count = 0;
      SessionBudget run(BudgetInput input) {
        count++;
        _field(tester, 'ratio').text = '91';
        return _reply(input, 16783769);
      }

      await tester.pumpWidget(_panel(run));
      expect(_action(tester), isNull);
      tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.resumed);
      await tester.pumpAndSettle();
      expect(count, 0);
      await _tap(tester, 'run');
      expect(count, 1);
      expect(_key('report'), findsNothing);
      expect(_action(tester), isNotNull);
    },
  );

  testWidgets(
    'native diagnostics are bounded and sanitized, never a substitute budget',
    (tester) async {
      var step = 0;
      SessionBudget run(BudgetInput input) => switch (step++) {
        0 => throw StateError('synthetic private detail'),
        1 => SessionBudget.check(input, version: () => 1, lookup: () => null),
        2 => _reply(input, -1),
        3 => _reply(input, -2),
        _ => _reply(input, 101),
      };
      await tester.pumpWidget(_panel(run));
      for (final issue in [
        BudgetIssue.failed,
        BudgetIssue.missing,
        BudgetIssue.rejected,
        BudgetIssue.failed,
        BudgetIssue.unexpected,
      ]) {
        await _tap(tester, 'run');
        expect(find.text(issue.message), findsOneWidget);
        expect(find.textContaining('private detail'), findsNothing);
        expect(find.textContaining('预计可留给历史'), findsNothing);
      }
      expect(step, 5);
    },
  );

  testWidgets(
    'chat navigation is lazy, leaves the workspace alone and retires hidden results',
    (tester) async {
      final files = _Memory();
      final controller = WorkspaceController(
        project: 'synthetic',
        files: files,
      );
      addTearDown(controller.dispose);
      final calls = <BudgetInput>[];
      SessionBudget run(BudgetInput input) {
        calls.add(input);
        return _reply(input, 16777216);
      }

      await tester.pumpWidget(
        MaterialApp(
          home: Scaffold(
            body: IdeShell(
              controller: controller,
              surfaces: IdeSurfaces(
                chat: (_, session) => SessionBudgetPanel.withRunner(
                  run,
                  visible: session.visible,
                ),
              ),
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();
      expect(
        find.byType(SessionBudgetPanel, skipOffstage: false),
        findsNothing,
      );
      expect((files.lists, files.opens), (1, 0));
      final chat = find.byKey(const ValueKey('ide.panel.chat'));
      await tester.tap(chat);
      await tester.pumpAndSettle();
      expect(find.text('本地会话预算预检'), findsOneWidget);
      expect(calls, isEmpty);
      await _tap(tester, 'run');
      expect(_key('report'), findsOneWidget);
      final stale = _action(tester)!;
      await tester.tap(find.byKey(const ValueKey('ide.panel.editor')));
      await tester.pumpAndSettle();
      stale();
      await tester.pump();
      expect(_key('run'), findsNothing);
      await tester.tap(chat);
      await tester.pumpAndSettle();
      expect(_key('report'), findsNothing);
      expect(calls, [_example]);
      expect((files.lists, files.opens), (1, 0));
      expect(controller.tabs, isEmpty);
      expect(tester.widget<IdeShell>(find.byType(IdeShell)).runtime, isNull);
      await tester.pumpWidget(const SizedBox.shrink());
    },
  );

  testWidgets(
    'narrow keyboard layout and 2x text retain scroll access without reruns',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(280, 300);
      tester.view.viewInsets = const FakeViewPadding(bottom: 50);
      addTearDown(tester.view.resetViewInsets);
      addTearDown(tester.view.resetPhysicalSize);
      addTearDown(tester.view.resetDevicePixelRatio);
      var count = 0;
      SessionBudget run(BudgetInput input) {
        count++;
        return _reply(input, 16762724);
      }

      await tester.pumpWidget(
        MaterialApp(
          home: Scaffold(
            body: MediaQuery(
              data: const MediaQueryData(textScaler: TextScaler.linear(2)),
              child: SessionBudgetPanel.withRunner(run, visible: true),
            ),
          ),
        ),
      );
      await _tap(tester, 'protocol');
      await _tap(tester, 'run');
      expect(find.text('预留超出预算：14492 tokens').hitTestable(), findsOneWidget);
      tester.view.resetViewInsets();
      tester.view.physicalSize = const Size(960, 520);
      await tester.pumpAndSettle();
      expect(count, 1);
      expect(tester.takeException(), isNull);
    },
  );
}

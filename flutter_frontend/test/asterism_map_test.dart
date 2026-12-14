import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:tianxuan_flutter_frontend/visual/zhuque_dock.dart';

Future<void> _show(
  WidgetTester tester,
  Map<int, AsterismReading> values,
) async {
  tester.view.devicePixelRatio = 1;
  tester.view.physicalSize = const Size(280, 318);
  addTearDown(tester.view.reset);
  await tester.pumpWidget(
    MaterialApp(
      theme: zhuqueTheme(Brightness.dark),
      home: Scaffold(
        body: MediaQuery(
          data: const MediaQueryData(
            size: Size(280, 318),
            textScaler: TextScaler.linear(1.8),
          ),
          child: AsterismMap(readings: values, bottom: const Text('主机原值')),
        ),
      ),
    ),
  );
  await tester.pumpAndSettle();
  expect(tester.takeException(), isNull);
}

void main() {
  testWidgets(
    'empty, blank and out-of-range data leave all diagnostics unconnected',
    (tester) async {
      await _show(tester, const {
        1: AsterismReading('  '),
        0: AsterismReading('越界'),
        29: AsterismReading('越界'),
      });
      expect(find.text('已获读数 0 / 28，未接 28 项'), findsOneWidget);
      expect(find.text('越界'), findsNothing);
      expect(find.text('主机原值'), findsOneWidget);
      for (int i = 0; i < 4; i++) {
        final key = find.byKey(PageStorageKey('asterism-sector-$i'));
        await tester.ensureVisible(key);
        await tester.pumpAndSettle();
        await tester.tap(key);
        await tester.pumpAndSettle();
      }
      expect(find.text('未接'), findsNWidgets(28));
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets(
    'a failed report still counts as a reading, never inferred health',
    (tester) async {
      await _show(tester, const {
        1: AsterismReading('未选择项目'),
        15: AsterismReading('视图不可用', status: AsterismStatus.failed),
        26: AsterismReading('12 MiB', status: AsterismStatus.attention),
      });
      expect(find.text('已获读数 3 / 28，未接 25 项'), findsOneWidget);
      expect(find.text('未选择项目'), findsOneWidget);
      expect(find.text('视图不可用'), findsOneWidget);
      expect(find.text('12 MiB'), findsOneWidget);
      expect(find.byIcon(Icons.check_circle_rounded), findsNothing);
      expect(find.byIcon(Icons.error_rounded), findsOneWidget);
      expect(find.byIcon(Icons.warning_rounded), findsOneWidget);
      expect(tester.takeException(), isNull);
    },
  );
}

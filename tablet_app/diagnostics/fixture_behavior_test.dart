import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:tianxuan_rewrite/fixture_workspace.dart';
import 'package:tianxuan_flutter_ui/tianxuan_flutter_ui.dart';

Future<FixtureWorkspace> make() async {
  final sandbox = await Directory.systemTemp.createTemp('fixture-diagnostic-');
  addTearDown(() async => sandbox.delete(recursive: true));
  return IOOverrides.runZoned(
    FixtureWorkspace.create,
    getSystemTempDirectory: () => sandbox,
  );
}

void main() {
  const project = FixtureWorkspace.project;
  test('leading U+FEFF: compare returned and re-read text, then immediately save again', () async {
    final files = await make();
    final doc = await files.open(project, 'README.md');
    final saved = await doc.save('\uFEFFabc');
    final reopened = await files.open(project, 'README.md');
    final same = saved.text == reopened.text;
    Object? failure;
    try {
      await saved.save('second');
    } on WorkspaceFault catch (e) {
      failure = e;
    }
    expect(
      {
        'returnedLength': saved.text.length,
        'reopenedLength': reopened.text.length,
        'same': same,
        'secondSave': failure,
      },
      {
        'returnedLength': 4,
        'reopenedLength': 4,
        'same': true,
        'secondSave': null,
      },
    );
  });
  test('stale snapshot after a same-path change and restoration of the original text', () async {
    final files = await make();
    final stale = await files.open(project, 'README.md');
    final doc = await files.open(project, 'README.md');
    final changed = await doc.save('intermediate revision');
    await changed.save(doc.text);
    await expectLater(
      stale.save('stale after A-B-A'),
      throwsA(WorkspaceFault.conflict),
    );
  });
}

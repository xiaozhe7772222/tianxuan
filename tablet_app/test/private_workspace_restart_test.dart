import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:tianxuan_rewrite/fixture_workspace.dart';

void main() {
  test(
    'a fresh owner sees saved files and keeps an empty saved file',
    () async {
      final files = await Directory.systemTemp.createTemp('tx-restart-test-');
      addTearDown(() => files.delete(recursive: true));
      const project = FixtureWorkspace.project;

      final first = await FixtureWorkspace.openPrivate(files);
      final readme = await first.open(project, 'README.md');
      final example = await first.open(project, 'src/main.rs');
      expect(readme.text, contains('天玄'));
      await readme.save('已保存的文本\n');
      await example.save('');

      final restarted = await FixtureWorkspace.openPrivate(files);
      expect((await restarted.open(project, 'README.md')).text, '已保存的文本\n');
      expect((await restarted.open(project, 'src/main.rs')).text, isEmpty);
      expect(await files.list().length, 1);
    },
  );
}

import 'package:flutter_test/flutter_test.dart';
import 'package:tianxuan_flutter_ui/tianxuan_flutter_ui.dart';
import 'package:tianxuan_rewrite/fixture_workspace.dart';

void main() {
  test('fixture exposes actual directories and text without opening existing projects', () async {
    final files = await FixtureWorkspace.create();
    final listing = await files.list(FixtureWorkspace.project, '');
    expect(listing.entries.map((entry) => entry.name), ['src', 'README.md']);
    final document = await files.open(FixtureWorkspace.project, 'src/main.rs');
    expect(document.text, contains('fn main()'));
    await expectLater(
      files.open('other project', 'README.md'),
      throwsA(WorkspaceFault.denied),
    );
    await expectLater(
      files.open(FixtureWorkspace.project, '../outside'),
      throwsA(WorkspaceFault.invalidPath),
    );
  });

  test(
    'save keeps UTF-8 bytes and rejects the stale original snapshot',
    () async {
      final files = await FixtureWorkspace.create();
      final original = await files.open(FixtureWorkspace.project, 'README.md');
      final saved = await original.save('天玄：重写预览 🧪\n');
      expect(
        (await files.open(FixtureWorkspace.project, 'README.md')).text,
        saved.text,
      );
      await expectLater(
        original.save('stale'),
        throwsA(WorkspaceFault.conflict),
      );
    },
  );
}

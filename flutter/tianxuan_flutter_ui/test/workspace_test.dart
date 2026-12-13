import 'dart:async';

import 'package:flutter_test/flutter_test.dart';
import 'package:tianxuan_flutter_ui/tianxuan_flutter_ui.dart';

import 'support/memory_files.dart';

void main() {
  late WorkspaceController work;
  late MemoryFiles files;
  setUp(() {
    files = MemoryFiles();
    work = WorkspaceController(project: 'demo', files: files);
    addTearDown(work.dispose);
  });

  test('folder A → B → A ignores stale data, banners and errors', () async {
    files.delayLists = true;
    final first = work.browse('src');
    final second = work.up();
    final third = work.browse('src');
    files.lists.first.complete(DirectorySnapshot([], limited: true));
    files.lists[1].completeError(StateError('private-path'));
    await Future.wait([first, second]);
    expect(work.loading, isTrue);
    expect(work.snapshot, isNull);
    expect(work.listFault, isNull);
    files.lists.last.complete(DirectorySnapshot([const WorkspaceEntry('x')]));
    await third;
    expect(work.directory, 'src');
    expect(work.snapshot!.entries.single.name, 'x');
    expect(work.snapshot!.limited, isFalse);
    expect(work.loading, isFalse);
  });

  test(
    'path escape and injected listing entries cannot open a target',
    () async {
      for (final path in [
        '/abs',
        '../x',
        'a/../b',
        'a//b',
        r'C:\tmp',
        'x\u0000y',
      ]) {
        await expectLater(work.open(path), throwsA(WorkspaceFault.invalidPath));
      }
      expect(files.reads, 0);
      files.delayLists = true;
      final read = work.refresh();
      files.lists.single.complete(
        DirectorySnapshot([const WorkspaceEntry('../x')]),
      );
      await read;
      expect(work.listFault, WorkspaceFault.invalidPath);
      expect(work.snapshot, isNull);
    },
  );

  test(
    'valid filenames preserve spaces and dotfiles without aliases',
    () async {
      files.data[' .abc '] = 'yes';
      await work.open(' .abc ');
      expect(work.current!.text.text, 'yes');
      expect(work.childPath(const WorkspaceEntry('.gitignore')), '.gitignore');
    },
  );

  test('stale read cannot populate a closed and reopened tab', () async {
    files.delayOpens = true;
    final a = work.open('a.txt');
    final old = work.current!;
    expect(work.close(old), isTrue);
    final b = work.open('a.txt');
    files.opens.last.complete(MemoryDocument(files, 'a.txt', 'new'));
    await b;
    files.opens.first.complete(MemoryDocument(files, 'a.txt', 'stale'));
    await a;
    expect(work.current!.text.text, 'new');
    expect(work.close(old), isFalse);
  });

  test(
    'failed read is not editable and does not expose raw host errors',
    () async {
      await work.open('a.txt');
      await work.open('missing');
      expect(work.current!.ready, isFalse);
      expect(work.current!.text.text, isEmpty);
      expect(work.current!.fault, WorkspaceFault.opening);
      expect(await work.save(work.current!), isFalse);
      files.data['missing'] = 'recovered';
      await work.open('missing');
      expect(work.current!.text.text, 'recovered');
    },
  );

  test(
    'rapid tab switching preserves the empty draft after failed save',
    () async {
      await work.open('a.txt');
      final a = work.current!;
      a.text.clear();
      files.nextFault = WorkspaceFault.writing;
      expect(await work.save(a), isFalse);
      expect(work.close(a), isFalse);
      await work.open('b.txt');
      await work.open('a.txt');
      expect(work.current, same(a));
      expect(a.text.text, isEmpty);
      expect(files.reads, 2);
      expect(await work.save(a), isTrue);
      expect(work.close(a), isTrue);
      await work.open('a.txt');
      expect(work.current!.text.text, isEmpty);
      expect(work.hasUnsaved, isFalse);
    },
  );

  test(
    'typing while saving retains the newer draft and updated base',
    () async {
      await work.open('a.txt');
      final a = work.current!;
      a.text.text = 'snapshot';
      files.writeGate = Completer<void>();
      final saving = work.save(a);
      expect(await work.save(a), isFalse);
      expect(work.close(a, discard: true), isFalse);
      expect(files.writes, 1);
      a.text.text = 'later';
      await work.open('b.txt');
      files.writeGate!.complete();
      expect(await saving, isFalse);
      expect(work.current!.name, 'b.txt');
      expect(a.dirty, isTrue);
      expect(a.text.text, 'later');
      expect(files.data['a.txt'], 'snapshot');
      expect(await work.save(a), isTrue);
      expect(files.data['a.txt'], 'later');
      expect(files.projects, {'demo'});
    },
  );

  test('conflicting host revision cannot be overwritten', () async {
    await work.open('a.txt');
    final a = work.current!;
    a.text.text = 'draft';
    files.data['a.txt'] = 'external';
    expect(await work.save(a), isFalse);
    expect(a.fault, WorkspaceFault.conflict);
    expect(a.text.text, 'draft');
    expect(files.data['a.txt'], 'external');
    expect(work.close(a), isFalse);
    expect(work.close(a, discard: true), isTrue);
    await work.open('a.txt');
    expect(work.current!.text.text, 'external');
  });

  test('UTF-8 cap is exact for multi-byte and malformed input', () {
    const limit = 4 * 1024 * 1024;
    expect(checkWorkspaceText('a' * limit), isNull);
    expect(checkWorkspaceText('🧭' * (limit ~/ 4)), isNull);
    expect(checkWorkspaceText('🧭' * (limit ~/ 4) + 'a'), WorkspaceFault.limit);
    expect(checkWorkspaceText('汉' * (limit ~/ 3 + 1)), WorkspaceFault.limit);
    expect(checkWorkspaceText('\ud800'), WorkspaceFault.nonText);
    expect(checkWorkspaceText('\udc00'), WorkspaceFault.nonText);
  });

  test('oversized read and write never commit', () async {
    final oversized = '字' * 1400000;
    files.data['large'] = oversized;
    await work.open('large');
    expect(work.current!.fault, WorkspaceFault.limit);
    expect(work.current!.ready, isFalse);
    await work.open('b.txt');
    work.current!.text.text = oversized;
    expect(await work.save(work.current!), isFalse);
    expect(work.current!.fault, WorkspaceFault.limit);
    expect(files.writes, isZero);
  });
}

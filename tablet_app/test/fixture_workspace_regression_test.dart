import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

import 'package:flutter_test/flutter_test.dart';
import 'package:tianxuan_flutter_ui/tianxuan_flutter_ui.dart';
import 'package:tianxuan_rewrite/fixture_workspace.dart';

const _project = FixtureWorkspace.project;
const _readme = 'README.md';
const _maxBytes = 4 * 1024 * 1024;
typedef _Fixture = ({FixtureWorkspace files, Directory root, File file});

Future<Directory> _privateArea() async {
  final area = await Directory.systemTemp.createTemp('tx-fixture-unit-');
  addTearDown(() async {
    if (await area.exists()) await area.delete(recursive: true);
  });
  return area;
}

Future<FixtureWorkspace> _createIn(Directory area) => IOOverrides.runZoned(
  FixtureWorkspace.create,
  getSystemTempDirectory: () => area,
);

Future<_Fixture> _fixture() async {
  final area = await _privateArea();
  final files = await _createIn(area);
  // Only inspect this test's own parent; never enumerate global temporary files.
  final created = await area.list(followLinks: false).toList();
  expect(created, hasLength(1));
  final root = Directory(
    await (created.single as Directory).resolveSymbolicLinks(),
  );
  return (files: files, root: root, file: File('${root.path}/$_readme'));
}

List<FileSystemEntity> _staging(Directory root) => root
    .listSync(followLinks: false)
    .where((e) => e.path.split('/').last.startsWith('.tx-save-'))
    .toList();

/// Pause the real writer when its temporary payload exists, before the final
/// revision read. Delegate metadata access outside the override to avoid
/// intercepting the test's own reads. No scheduler sleeps or timing guesses.
Future<WorkspaceDocument> _whileStaged(
  _Fixture f,
  WorkspaceDocument base,
  String text,
  Future<void> Function() inspect,
) async {
  final reached = Completer<void>();
  final resume = Completer<void>();
  final outside = Zone.current;
  final save = IOOverrides.runZoned(
    () => base.save(text),
    fseGetType: (path, followLinks) async {
      if (path == f.file.path &&
          !followLinks &&
          !reached.isCompleted &&
          _staging(f.root).isNotEmpty) {
        reached.complete();
        await resume.future;
      }
      return outside.run(
        () => FileSystemEntity.type(path, followLinks: followLinks),
      );
    },
  );
  try {
    await Future.any<void>([
      reached.future,
      save.then<void>(
        (_) => fail('write completed without a staged revision check'),
      ),
    ]).timeout(const Duration(seconds: 10));
    final stage = _staging(f.root).single;
    expect(stage, isA<Directory>());
    expect(await File('${stage.path}/payload').readAsString(), text);
    await inspect();
  } finally {
    resume.complete();
  }
  return save;
}

/// The only injected behavior is a real append after the initial size check.
class _GrowsBeforeRead implements File {
  _GrowsBeforeRead(this.file);
  final File file;
  int? checkedLength;
  int reads = 0;
  @override
  Future<String> resolveSymbolicLinks() => file.resolveSymbolicLinks();
  @override
  Future<int> length() async {
    final length = await file.length();
    checkedLength = length;
    return length;
  }

  @override
  Future<Uint8List> readAsBytes() async {
    reads++;
    expect(checkedLength, _maxBytes);
    await file.writeAsBytes([0x61], mode: FileMode.append, flush: true);
    return file.readAsBytes();
  }

  @override
  dynamic noSuchMethod(Invocation invocation) => throw UnsupportedError(
    'Unexpected file access in growth test: ${invocation.memberName}',
  );
}

/// The real staging file and cleanup stay in place. Only the final rename
/// fails, independent of host permission bits and the UID running the test.
class _RejectedCommit implements File {
  _RejectedCommit(this.delegate, this.expectedDestination);
  final File delegate;
  final String expectedDestination;
  int renames = 0;
  bool sawFlushedPayload = false;

  @override
  Future<File> writeAsString(
    String contents, {
    FileMode mode = FileMode.write,
    Encoding encoding = utf8,
    bool flush = false,
  }) async {
    await delegate.writeAsString(
      contents,
      mode: mode,
      encoding: encoding,
      flush: flush,
    );
    sawFlushedPayload = flush && await delegate.readAsString() == contents;
    return this;
  }

  @override
  Future<File> rename(String newPath) async {
    renames++;
    expect(newPath, expectedDestination);
    throw const FileSystemException('simulated replacement failure');
  }

  @override
  Future<bool> exists() => delegate.exists();

  @override
  Future<FileSystemEntity> delete({bool recursive = false}) =>
      delegate.delete(recursive: recursive);

  @override
  dynamic noSuchMethod(Invocation invocation) => throw UnsupportedError(
    'Unexpected file access in commit test: ${invocation.memberName}',
  );
}

/// Expose a real completed read while its Future is still pending. A caller
/// must never receive those bytes under a later successful save's identity.
class _PausedRead implements File {
  _PausedRead(this.file);
  final File file;
  final reached = Completer<void>();
  final resume = Completer<void>();

  @override
  Future<String> resolveSymbolicLinks() => file.resolveSymbolicLinks();

  @override
  Future<int> length() => file.length();

  @override
  Future<Uint8List> readAsBytes() async {
    final bytes = await file.readAsBytes();
    reached.complete();
    await resume.future;
    return bytes;
  }

  @override
  dynamic noSuchMethod(Invocation invocation) => throw UnsupportedError(
    'Unexpected file access in paused read: ${invocation.memberName}',
  );
}

void main() {
  test('failed final rename preserves old bytes, clears staging and keeps the draft retryable', () async {
    final f = await _fixture();
    final work = WorkspaceController(project: _project, files: f.files);
    addTearDown(work.dispose);
    await work.open(_readme);
    final buffer = work.current!;
    final old = await f.file.readAsBytes();
    final base = buffer.savedText;
    buffer.text.text = 'change pending replacement';
    final outside = Zone.current;
    _RejectedCommit? rejected;
    final saved = await IOOverrides.runZoned(
      () => work.save(buffer),
      createFile: (path) {
        final real = outside.run(() => File(path));
        if (!path.startsWith('${f.root.path}/.tx-save-') ||
            !path.endsWith('/payload')) {
          return real;
        }
        return rejected ??= _RejectedCommit(real, f.file.path);
      },
    );
    expect(saved, isFalse);
    expect(rejected, isNotNull);
    expect(rejected!.sawFlushedPayload, isTrue);
    expect(rejected!.renames, 1);
    expect(await f.file.readAsBytes(), old);
    expect(buffer.fault, WorkspaceFault.writing);
    expect(buffer.savedText, base);
    expect(buffer.text.text, 'change pending replacement');
    expect(buffer.dirty, isTrue);
    expect(work.writing, isFalse);
    expect(_staging(f.root), isEmpty);
    expect(await work.save(buffer), isTrue);
    expect(buffer.fault, isNull);
    expect(await f.file.readAsString(), 'change pending replacement');
    expect(_staging(f.root), isEmpty);
  });

  test('simultaneous same-path writer loses without blocking reads or another path', () async {
    final f = await _fixture();
    final first = await f.files.open(_project, _readme);
    final second = await f.files.open(_project, _readme);
    final other = await f.files.open(_project, 'src/main.rs');
    final saved = await _whileStaged(f, first, 'first writer', () async {
      expect((await f.files.open(_project, _readme)).text, first.text);
      final listing = await f.files.list(_project, '');
      expect(listing.entries.map((e) => e.name), ['src', _readme]);
      await expectLater(
        second.save('second writer'),
        throwsA(WorkspaceFault.conflict),
      );
      await other.save('independent file');
      expect(
        (await f.files.open(_project, 'src/main.rs')).text,
        'independent file',
      );
    });
    expect(first.text, second.text);
    expect(saved.text, 'first writer');
    expect(await f.file.readAsString(), saved.text);
    expect(_staging(f.root), isEmpty);
    await saved.save('next revision');
    expect(await f.file.readAsString(), 'next revision');
  });

  test('external edit after staging wins; conflict cleans up and releases the path', () async {
    final f = await _fixture();
    final before = await f.files.open(_project, _readme);
    await expectLater(
      _whileStaged(f, before, 'app draft', () async {
        await f.file.writeAsString('external edit', flush: true);
      }),
      throwsA(WorkspaceFault.conflict),
    );
    expect(await f.file.readAsString(), 'external edit');
    expect(_staging(f.root), isEmpty);
    final fresh = await f.files.open(_project, _readme);
    await fresh.save('retried after review');
    expect(await f.file.readAsString(), 'retried after review');
  });

  test('non-text revision after staging survives failure, with no staged file or stuck writer', () async {
    final f = await _fixture();
    final before = await f.files.open(_project, _readme);
    const malformed = [0xed, 0xa0, 0x80];
    await expectLater(
      _whileStaged(f, before, 'app draft', () async {
        await f.file.writeAsBytes(malformed, flush: true);
      }),
      throwsA(WorkspaceFault.nonText),
    );
    expect(await f.file.readAsBytes(), malformed);
    expect(_staging(f.root), isEmpty);
    await f.file.writeAsString(before.text, flush: true);
    await before.save('writer unlocked');
    expect(await f.file.readAsString(), 'writer unlocked');
  });

  test('same project and path in independent instances do not share files or write locks', () async {
    final area = await _privateArea();
    final pair = await Future.wait([_createIn(area), _createIn(area)]);
    final docs = await Future.wait(pair.map((f) => f.open(_project, _readme)));
    expect(docs.first.text, docs.last.text);
    await Future.wait([
      docs.first.save('instance A'),
      docs.last.save('instance B'),
    ]);
    expect((await pair.first.open(_project, _readme)).text, 'instance A');
    expect((await pair.last.open(_project, _readme)).text, 'instance B');
    final fresh = await _createIn(area);
    expect((await fresh.open(_project, _readme)).text, docs.first.text);
    expect(await area.list(followLinks: false).length, 3);
  });

  test('a missing target maps to a stable write failure without recreating it or losing the draft', () async {
    final f = await _fixture();
    final work = WorkspaceController(project: _project, files: f.files);
    addTearDown(work.dispose);
    await work.open(_readme);
    final buffer = work.current!;
    final base = buffer.savedText!;
    buffer.text.text = 'unsaved text';
    await f.file.delete();
    for (var i = 0; i < 2; i++) {
      expect(await work.save(buffer), isFalse);
      expect(buffer.fault, WorkspaceFault.writing);
      expect(buffer.savedText, base);
      expect(buffer.text.text, 'unsaved text');
      expect(buffer.dirty, isTrue);
      expect(work.writing, isFalse);
      expect(work.close(buffer), isFalse);
      expect(await f.file.exists(), isFalse);
      expect(_staging(f.root), isEmpty);
    }
    await f.file.writeAsString(base, flush: true);
    expect(await work.save(buffer), isTrue);
    expect(buffer.fault, isNull);
    expect(buffer.dirty, isFalse);
    expect(await f.file.readAsString(), 'unsaved text');
  });

  test(
    '4 MiB UTF-8 multibyte text round-trips; one extra byte cannot replace it',
    () async {
      final f = await _fixture();
      final doc = await f.files.open(_project, _readme);
      final boundary = '🌙' * (_maxBytes ~/ 4);
      expect(boundary.length, lessThan(_maxBytes));
      expect(utf8.encode(boundary).length, _maxBytes);
      final saved = await doc.save(boundary);
      expect(await f.file.length(), _maxBytes);
      expect((await f.files.open(_project, _readme)).text == boundary, isTrue);
      await expectLater(
        saved.save('${boundary}a'),
        throwsA(WorkspaceFault.limit),
      );
      expect(await f.file.length(), _maxBytes);
      expect((await f.files.open(_project, _readme)).text == boundary, isTrue);
      expect(_staging(f.root), isEmpty);
      await saved.save('');
      expect(await f.file.length(), 0);
      expect((await f.files.open(_project, _readme)).text, isEmpty);
    },
  );

  test('over-limit on disk takes precedence over invalid bytes and resists an old snapshot', () async {
    final f = await _fixture();
    final old = await f.files.open(_project, _readme);
    final oversized = Uint8List(_maxBytes + 1);
    oversized.last = 0xff;
    await f.file.writeAsBytes(oversized, flush: true);
    await expectLater(
      f.files.open(_project, _readme),
      throwsA(WorkspaceFault.limit),
    );
    await expectLater(
      old.save('do not replace'),
      throwsA(WorkspaceFault.limit),
    );
    expect(await f.file.length(), _maxBytes + 1);
    expect((await f.file.readAsBytes()).last, 0xff);
    expect(_staging(f.root), isEmpty);
    await f.file.writeAsString(old.text, flush: true);
    await old.save('retry after size failure');
    expect(await f.file.readAsString(), 'retry after size failure');
  });

  test('open rechecks the bytes when a regular file grows beyond the limit after stat', () async {
    final f = await _fixture();
    await f.file.writeAsBytes(Uint8List(_maxBytes), flush: true);
    final grow = _GrowsBeforeRead(f.file);
    final outside = Zone.current;
    await expectLater(
      IOOverrides.runZoned(
        () => f.files.open(_project, _readme),
        createFile: (path) =>
            path == f.file.path ? grow : outside.run(() => File(path)),
      ),
      throwsA(WorkspaceFault.limit),
    );
    expect(grow.checkedLength, _maxBytes);
    expect(grow.reads, 1);
    expect(await f.file.length(), _maxBytes + 1);
  });

  test('malformed UTF-8 never yields a replacement document or permits stale overwrite', () async {
    final f = await _fixture();
    final old = await f.files.open(_project, _readme);
    for (final bytes in const <List<int>>[
      [0x80],
      [0xc0, 0xaf],
      [0xe2, 0x82],
      [0xed, 0xa0, 0x80],
      [0xf4, 0x90, 0x80, 0x80],
      [0x61, 0xff],
    ]) {
      await f.file.writeAsBytes(bytes, flush: true);
      await expectLater(
        f.files.open(_project, _readme),
        throwsA(WorkspaceFault.nonText),
      );
      await expectLater(
        old.save('never written'),
        throwsA(WorkspaceFault.nonText),
      );
      expect(await f.file.readAsBytes(), bytes);
      expect(_staging(f.root), isEmpty);
    }
    await f.file.writeAsString(old.text, flush: true);
    await old.save('recovered');
    expect(await f.file.readAsString(), 'recovered');
  });

  test('unpaired UTF-16 surrogates fail before writing, and leave the handle reusable', () async {
    final f = await _fixture();
    final doc = await f.files.open(_project, _readme);
    final oldBytes = await f.file.readAsBytes();
    for (final units in const <List<int>>[
      [0xd800],
      [0xdc00],
      [0xdfff, 0xd800],
      [0xd800, 0x41],
      [0x41, 0xd800],
    ]) {
      await expectLater(
        doc.save(String.fromCharCodes(units)),
        throwsA(WorkspaceFault.nonText),
      );
      expect(await f.file.readAsBytes(), oldBytes);
      expect(_staging(f.root), isEmpty);
    }
    await doc.save('合法 🧪');
    expect(await f.file.readAsString(), '合法 🧪');
  });

  test('empty, absolute, ambiguous, drive-prefixed and control names fail at the host boundary', () async {
    final f = await _fixture();
    await expectLater(
      f.files.open(_project, ''),
      throwsA(WorkspaceFault.invalidPath),
    );
    final invalid = [
      '/absolute',
      '//share',
      'src/',
      'src//main.rs',
      './README.md',
      'src/./main.rs',
      'src/../README.md',
      'C:relative',
      'z:/absolute',
      r'src\main.rs',
      for (final code in [...List.generate(32, (i) => i), 127])
        'a${String.fromCharCode(code)}b',
    ];
    for (final name in invalid) {
      await expectLater(
        f.files.open(_project, name),
        throwsA(WorkspaceFault.invalidPath),
      );
      await expectLater(
        f.files.list(_project, name),
        throwsA(WorkspaceFault.invalidPath),
      );
    }
    expect(_staging(f.root), isEmpty);
  });

  test('a link alias, an intermediate link and a dangling link are all hidden and denied', () async {
    final f = await _fixture();
    await Link('${f.root.path}/alias').create(f.file.path);
    await Link('${f.root.path}/folder').create('${f.root.path}/src');
    await Link('${f.root.path}/dangling').create('${f.root.path}/missing');
    final names = (await f.files.list(_project, '')).entries.map((e) => e.name);
    expect(names, ['src', _readme]);
    for (final name in ['alias', 'folder/main.rs', 'dangling']) {
      await expectLater(
        f.files.open(_project, name),
        throwsA(WorkspaceFault.denied),
      );
    }
    await expectLater(
      f.files.list(_project, 'folder'),
      throwsA(WorkspaceFault.denied),
    );
  });

  test(
    'a previously opened path replaced by a link cannot redirect a save',
    () async {
      final f = await _fixture();
      final doc = await f.files.open(_project, _readme);
      final target = File('${f.root.path}/target.txt');
      await target.writeAsString(doc.text, flush: true);
      await f.file.delete();
      final link = await Link(f.file.path).create(target.path);
      await expectLater(
        doc.save('do not redirect'),
        throwsA(WorkspaceFault.denied),
      );
      expect(await target.readAsString(), doc.text);
      expect(await link.target(), target.path);
      expect(_staging(f.root), isEmpty);
      await link.delete();
      await f.file.writeAsString(doc.text, flush: true);
      await doc.save('valid retry');
      expect(await f.file.readAsString(), 'valid retry');
      expect(await target.readAsString(), doc.text);
    },
  );

  test(
    'the 1,000-entry cap counts only visible items; 1,001 reports truncation',
    () async {
      final f = await _fixture();
      final folder = Directory('${f.root.path}/entries');
      await folder.create();
      await Directory('${folder.path}/.tx-save-hidden').create();
      await Link('${folder.path}/link').create(f.file.path);
      final expected = <String>[];
      for (var i = 0; i < 1000; i++) {
        final name = 'f${i.toString().padLeft(4, '0')}';
        File('${folder.path}/$name').createSync();
        expected.add(name);
      }
      final exact = await f.files.list(_project, 'entries');
      expect(exact.limited, isFalse);
      expect(exact.entries.map((e) => e.name), expected);
      await File('${folder.path}/extra').create();
      final limited = await f.files.list(_project, 'entries');
      final names = limited.entries.map((e) => e.name).toList();
      expect(limited.limited, isTrue);
      expect(names, hasLength(1000));
      expect(names.toSet(), hasLength(1000));
      expect(names, orderedEquals(names.toList()..sort()));
      expect(names.every({...expected, 'extra'}.contains), isTrue);
      // Directory iteration order determines the retained subset; require no
      // specific omitted filename once the limit has been reached.
      expect(exact.entries.map((e) => e.name), expected);
    },
  );

  test(
    'leading U+FEFF remains text on disk, through reopen, and on the next save',
    () async {
      final f = await _fixture();
      var doc = await f.files.open(_project, _readme);
      for (final text in [
        '\uFEFF',
        '\uFEFFabc',
        '\uFEFF\uFEFF多字节 🧪\r\n',
        'before\uFEFFafter',
        '\uFEFEnear miss',
        'plain',
        '',
      ]) {
        doc = await doc.save(text);
        expect(doc.text, text);
        expect(await f.file.readAsBytes(), utf8.encode(text));
        expect((await f.files.open(_project, _readme)).text, text);
      }
      expect(_staging(f.root), isEmpty);
    },
  );

  test('adding or removing just the leading U+FEFF after staging prevents replacement', () async {
    final f = await _fixture();
    for (final (start, external) in [
      ('abc', '\uFEFFabc'),
      ('\uFEFFabc', 'abc'),
    ]) {
      await f.file.writeAsBytes(utf8.encode(start), flush: true);
      final doc = await f.files.open(_project, _readme);
      expect(doc.text, start);
      await expectLater(
        _whileStaged(f, doc, 'draft', () async {
          await f.file.writeAsBytes(utf8.encode(external), flush: true);
        }),
        throwsA(WorkspaceFault.conflict),
      );
      expect(await f.file.readAsBytes(), utf8.encode(external));
      expect(_staging(f.root), isEmpty);
    }
  });

  test(
    'leading U+FEFF counts as three bytes at the exact UTF-8 size limit',
    () async {
      final f = await _fixture();
      final doc = await f.files.open(_project, _readme);
      final body = 'x' * (_maxBytes - 3);
      final text = '\uFEFF$body';
      final saved = await doc.save(text);
      expect(await f.file.length(), _maxBytes);
      expect((await f.files.open(_project, _readme)).text == text, isTrue);
      await expectLater(saved.save('${text}x'), throwsA(WorkspaceFault.limit));
      expect(await f.file.length(), _maxBytes);
      await saved.save('ok');
      expect(await f.file.readAsString(), 'ok');
    },
  );

  test(
    'partial UTF-8 markers and malformed bytes after a marker stay invalid',
    () async {
      final f = await _fixture();
      final doc = await f.files.open(_project, _readme);
      for (final bytes in const <List<int>>[
        [0xef],
        [0xef, 0xbb],
        [0xef, 0xbb, 0xbf, 0x80],
        [0xef, 0xbb, 0xbf, 0xed, 0xa0, 0x80],
      ]) {
        await f.file.writeAsBytes(bytes, flush: true);
        await expectLater(
          f.files.open(_project, _readme),
          throwsA(WorkspaceFault.nonText),
        );
        await expectLater(doc.save('blocked'), throwsA(WorkspaceFault.nonText));
        expect(await f.file.readAsBytes(), bytes);
      }
    },
  );

  test(
    'revision: restoring A after B rejects all old handles without changing A',
    () async {
      final f = await _fixture();
      final stale = await f.files.open(_project, _readme);
      final first = await f.files.open(_project, _readme);
      final middle = await first.save('B');
      final latest = await middle.save(first.text);
      expect(latest.text, stale.text);
      for (final handle in [stale, first, middle]) {
        await expectLater(
          handle.save('stale write'),
          throwsA(WorkspaceFault.conflict),
        );
        expect(await f.file.readAsString(), latest.text);
        expect(_staging(f.root), isEmpty);
      }
      await latest.save('newest');
      expect(await f.file.readAsString(), 'newest');
    },
  );

  test('revision: successful same-byte replacement is a new version of this path only', () async {
    final f = await _fixture();
    final first = await f.files.open(_project, _readme);
    final same = await f.files.open(_project, _readme);
    final other = await f.files.open(_project, 'src/main.rs');
    final latest = await first.save(first.text);
    await expectLater(same.save('old'), throwsA(WorkspaceFault.conflict));
    await expectLater(first.save('consumed'), throwsA(WorkspaceFault.conflict));
    await other.save('independent');
    await latest.save('accepted');
    expect((await f.files.open(_project, 'src/main.rs')).text, 'independent');
    expect(await f.file.readAsString(), 'accepted');
    expect(_staging(f.root), isEmpty);
  });

  test(
    'revision: an open spanning A-B-A never adopts a newer save identity',
    () async {
      final f = await _fixture();
      final first = await f.files.open(_project, _readme);
      final paused = _PausedRead(f.file);
      final outside = Zone.current;
      final pending = IOOverrides.runZoned(
        () => f.files.open(_project, _readme),
        createFile: (path) =>
            path == f.file.path ? paused : outside.run(() => File(path)),
      );
      try {
        await Future.any<void>([
          paused.reached.future,
          pending.then<void>(
            (_) => fail('open completed without reaching the read barrier'),
          ),
        ]).timeout(const Duration(seconds: 10));
        final changed = await first.save('B');
        await changed.save(first.text);
      } finally {
        paused.resume.complete();
      }
      await expectLater(pending, throwsA(WorkspaceFault.conflict));
      final fresh = await f.files.open(_project, _readme);
      expect(fresh.text, first.text);
      await fresh.save('fresh write');
      expect(await f.file.readAsString(), 'fresh write');
    },
  );

  test(
    'revision: an editor keeps its draft and saved baseline on A-B-A conflict',
    () async {
      final f = await _fixture();
      final work = WorkspaceController(project: _project, files: f.files);
      addTearDown(work.dispose);
      await work.open(_readme);
      final buffer = work.current!;
      final base = buffer.savedText!;
      buffer.text.text = 'pending draft';
      final other = await f.files.open(_project, _readme);
      final changed = await other.save('B');
      final latest = await changed.save(base);
      expect(await work.save(buffer), isFalse);
      expect(buffer.fault, WorkspaceFault.conflict);
      expect(buffer.savedText, base);
      expect(buffer.text.text, 'pending draft');
      expect(buffer.dirty, isTrue);
      expect(work.writing, isFalse);
      expect(work.close(buffer), isFalse);
      expect(await f.file.readAsString(), base);
      expect(_staging(f.root), isEmpty);
      await latest.save('current handle survives');
      expect(await f.file.readAsString(), 'current handle survives');
    },
  );
}

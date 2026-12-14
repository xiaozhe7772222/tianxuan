import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

import 'package:flutter_test/flutter_test.dart';
import 'package:tianxuan_flutter_ui/tianxuan_flutter_ui.dart';
import 'package:tianxuan_rewrite/fixture_workspace.dart';

import 'fixture_evidence.dart';

const _project = FixtureWorkspace.project;
const _file = 'README.md';
const _opening = FixtureSignalKind.openStarted;
const _opened = FixtureSignalKind.documentOpened;
const _noRead = FixtureSignalKind.openNotEstablished;
const _saving = FixtureSignalKind.saveStarted;
const _changed = FixtureSignalKind.changedTextCommitted;
const _same = FixtureSignalKind.sameTextReplaced;
const _noCommit = FixtureSignalKind.commitNotEstablished;
const _stopped = FixtureSignalKind.observationStopped;

class _Case {
  _Case(this.files, this.root, this.events);
  final FixtureEvidenceFiles files;
  final Directory root;
  final List<FixtureSignal> events;
  File get file => File('${root.path}/$_file');
  Iterable<FixtureSignalKind> get kinds => events.map((event) => event.kind);
  Future<WorkspaceDocument> open() => files.open(_project, _file);
  WorkspaceController controller() {
    final controller = WorkspaceController(project: _project, files: files);
    addTearDown(controller.dispose);
    return controller;
  }
}

Future<_Case> _fixture({FixtureListener? listener}) async {
  // Only this test's own parent is ever enumerated or removed.
  final area = await Directory.systemTemp.createTemp('tx-observation-review-');
  addTearDown(() async {
    if (await area.exists()) await area.delete(recursive: true);
  });
  final fixture = await IOOverrides.runZoned(
    FixtureWorkspace.create,
    getSystemTempDirectory: () => area,
  );
  final created = await area.list(followLinks: false).single as Directory;
  final root = Directory(await created.resolveSymbolicLinks());
  final events = <FixtureSignal>[];
  final files = FixtureEvidenceFiles(fixture, listener ?? events.add);
  addTearDown(files.stopObserving);
  return _Case(files, root, events);
}

void _pair(_Case f, int start, int end) {
  final a = f.events[start];
  final b = f.events[end];
  expect(a.binding, same(f.files.binding));
  expect(b.binding, same(f.files.binding));
  expect(a.attempt, isNotNull);
  expect(a.attempt, same(b.attempt));
}

/// Delegate real bytes and replacement. Only the requested checkpoints are
/// intercepted. An explicit throw before rename simulates a failed replacement.
final class _ObservedFile implements File {
  _ObservedFile(this.file, {this.onRead, this.beforeRename, this.afterRename});

  final File file;
  final Future<void> Function()? onRead;
  final Future<void> Function(String target)? beforeRename;
  final Future<void> Function()? afterRename;

  @override
  Directory get parent => file.parent;
  @override
  Future<String> resolveSymbolicLinks() => file.resolveSymbolicLinks();
  @override
  Future<int> length() => file.length();

  @override
  Future<Uint8List> readAsBytes() async {
    final bytes = await file.readAsBytes();
    await onRead?.call();
    return bytes;
  }

  @override
  Future<File> writeAsString(
    String contents, {
    FileMode mode = FileMode.write,
    Encoding encoding = utf8,
    bool flush = false,
  }) async {
    await file.writeAsString(
      contents,
      mode: mode,
      encoding: encoding,
      flush: flush,
    );
    return this;
  }

  @override
  Future<File> rename(String newPath) async {
    await beforeRename?.call(newPath);
    final result = await file.rename(newPath);
    await afterRename?.call();
    return result;
  }

  @override
  Future<bool> exists() => file.exists();

  @override
  Future<FileSystemEntity> delete({bool recursive = false}) =>
      file.delete(recursive: recursive);

  @override
  dynamic noSuchMethod(Invocation invocation) =>
      throw StateError('Unexpected file operation in review');
}

Future<T> _during<T>(
  _Case f,
  Future<T> Function() work, {
  Future<void> Function()? onRead,
  Future<void> Function(String target)? beforeRename,
  Future<void> Function()? afterRename,
}) {
  final outside = Zone.current;
  final readme = f.file.path;
  final tempPrefix = '${f.root.path}/.tx-save-';
  return IOOverrides.runZoned(
    work,
    createFile: (path) {
      final real = outside.run(() => File(path));
      if (path == readme && onRead != null) {
        return _ObservedFile(real, onRead: () => outside.run(onRead));
      }
      if (path.startsWith(tempPrefix) && path.endsWith('/payload')) {
        return _ObservedFile(
          real,
          beforeRename: beforeRename == null
              ? null
              : (path) => outside.run(() => beforeRename(path)),
          afterRename: afterRename == null
              ? null
              : () => outside.run(afterRename),
        );
      }
      return real;
    },
  );
}

void main() {
  test('creation, listing and a cached editor produce no new read or write evidence', () async {
    final f = await _fixture();
    final work = f.controller();
    await work.refresh();
    expect(work.snapshot!.entries.map((e) => e.name), ['src', _file]);
    expect(f.events, isEmpty);
    await work.open(_file);
    expect(f.kinds, [_opening, _opened]);
    _pair(f, 0, 1);
    await work.open(_file);
    expect(await work.save(work.current!), isTrue);
    expect(f.kinds, [_opening, _opened]);
  });

  test(
    'successful outer open follows real bytes and strict BOM decoding',
    () async {
      final f = await _fixture();
      const body = '\uFEFF\uFEFF中文 🧪\r\n';
      await f.file.writeAsBytes(utf8.encode(body), flush: true);
      var reads = 0;
      final doc = await _during(
        f,
        f.open,
        onRead: () async {
          reads++;
          expect(f.kinds, [_opening]);
        },
      );
      expect(reads, 1);
      expect(doc.text, body);
      expect(f.kinds, [_opening, _opened]);
      _pair(f, 0, 1);
    },
  );

  test('failed project, path, UTF-8 and missing-file reads keep their original errors', () async {
    final f = await _fixture();
    await expectLater(
      f.files.open('other', _file),
      throwsA(WorkspaceFault.denied),
    );
    await expectLater(
      f.files.open(_project, '../out'),
      throwsA(WorkspaceFault.invalidPath),
    );
    await f.file.writeAsBytes([0xef, 0xbb, 0xbf, 0xff], flush: true);
    await expectLater(f.open(), throwsA(WorkspaceFault.nonText));
    await f.file.delete();
    await expectLater(f.open(), throwsA(isA<FileSystemException>()));
    expect(f.kinds, [
      for (var i = 0; i < 4; i++) ...[_opening, _noRead],
    ]);
    for (var i = 0; i < 8; i += 2) {
      _pair(f, i, i + 1);
    }
  });

  test('neither internal save read nor flushed staging is an outer open or a commit', () async {
    final f = await _fixture();
    var document = await f.open();
    final old = document.text;
    f.events.clear();
    var reads = 0;
    var renames = 0;
    var replaced = 0;
    document = await _during(
      f,
      () => document.save('new text'),
      onRead: () async {
        reads++;
        expect(f.kinds, [_saving]);
      },
      beforeRename: (path) async {
        renames++;
        expect(path, f.file.path);
        expect(await f.file.readAsString(), old);
        final stage = await f.root
            .list(followLinks: false)
            .where(
              (entry) => entry.path.split('/').last.startsWith('.tx-save-'),
            )
            .single;
        expect(await File('${stage.path}/payload').readAsString(), 'new text');
        expect(f.kinds, [_saving]);
      },
      afterRename: () async {
        replaced++;
        expect(await f.file.readAsString(), 'new text');
        expect(f.kinds, [_saving]);
      },
    );
    expect([reads, renames, replaced], [2, 1, 1]);
    expect(f.kinds, [_saving, _changed]);
    _pair(f, 0, 1);
    document = await document.save('next text');
    expect(await f.file.readAsString(), 'next text');
    expect(f.kinds, [_saving, _changed, _saving, _changed]);
    _pair(f, 2, 3);
    expect(f.events[0].attempt, isNot(same(f.events[2].attempt)));
  });

  test(
    'a rejected final rename never reports a commit and permits retry',
    () async {
      final f = await _fixture();
      final document = await f.open();
      final old = await f.file.readAsBytes();
      final failed = FileSystemException('simulated final replacement failure');
      f.events.clear();
      var attempts = 0;
      await expectLater(
        _during(
          f,
          () => document.save('draft'),
          beforeRename: (path) async {
            expect(path, f.file.path);
            attempts++;
            throw failed;
          },
        ),
        throwsA(same(failed)),
      );
      expect(attempts, 1);
      expect(f.kinds, [_saving, _noCommit]);
      expect(await f.file.readAsBytes(), old);
      expect(
        await f.root.list().where((e) => e.path.contains('/.tx-save-')).isEmpty,
        isTrue,
      );
      await document.save('retry');
      expect(await f.file.readAsString(), 'retry');
      expect(f.kinds, [_saving, _noCommit, _saving, _changed]);
    },
  );

  test('an external content conflict or invalid text never leaks the save checks as reads', () async {
    final f = await _fixture();
    final doc = await f.open();
    await f.file.writeAsString('external', flush: true);
    f.events.clear();
    await expectLater(doc.save('edit'), throwsA(WorkspaceFault.conflict));
    await expectLater(
      doc.save(String.fromCharCode(0xd800)),
      throwsA(WorkspaceFault.nonText),
    );
    expect(await f.file.readAsString(), 'external');
    expect(f.kinds, [_saving, _noCommit, _saving, _noCommit]);
  });

  test(
    'same-byte replacement changes revision but is not a changed text commit',
    () async {
      final f = await _fixture();
      final a = await f.open();
      final b = await f.open();
      f.events.clear();
      final next = await a.save(a.text);
      await expectLater(b.save('stale'), throwsA(WorkspaceFault.conflict));
      await expectLater(a.save('consumed'), throwsA(WorkspaceFault.conflict));
      await next.save('fresh');
      expect(f.kinds, [
        _saving,
        _same,
        _saving,
        _noCommit,
        _saving,
        _noCommit,
        _saving,
        _changed,
      ]);
      expect(await f.file.readAsString(), 'fresh');
    },
  );

  test(
    'controller false after another edit does not hide a completed replacement',
    () async {
      final f = await _fixture();
      final work = f.controller();
      await work.open(_file);
      final buffer = work.current!;
      f.events.clear();
      buffer.text.text = 'sent';
      final clean = await _during(
        f,
        () => work.save(buffer),
        beforeRename: (_) async {
          expect(f.kinds, [_saving]);
          buffer.text.text = 'new local edit';
        },
      );
      expect(clean, isFalse);
      expect(buffer.dirty, isTrue);
      expect(buffer.text.text, 'new local edit');
      expect(buffer.savedText, 'sent');
      expect(await f.file.readAsString(), 'sent');
      expect(f.kinds, [_saving, _changed]);
    },
  );

  test('overlapping same-path attempts retain distinct ownership and original conflict behavior', () async {
    final f = await _fixture();
    final first = await f.open();
    final second = await f.open();
    f.events.clear();
    await _during(
      f,
      () => first.save('first'),
      beforeRename: (_) async {
        await expectLater(
          second.save('second'),
          throwsA(WorkspaceFault.conflict),
        );
      },
    );
    expect(f.kinds, [_saving, _saving, _noCommit, _changed]);
    _pair(f, 0, 3);
    _pair(f, 1, 2);
    expect(f.events[0].attempt, isNot(same(f.events[1].attempt)));
    expect(await f.file.readAsString(), 'first');
  });

  test(
    'an open spanning A-B-A is rejected even though bytes match again',
    () async {
      final f = await _fixture();
      final original = await f.open();
      f.events.clear();
      var intercepted = 0;
      await expectLater(
        _during(
          f,
          f.open,
          onRead: () async {
            intercepted++;
            final changed = await original.save('B');
            await changed.save(original.text);
          },
        ),
        throwsA(WorkspaceFault.conflict),
      );
      expect(intercepted, 1);
      expect(f.kinds, [
        _opening,
        _saving,
        _changed,
        _saving,
        _changed,
        _noRead,
      ]);
      _pair(f, 0, 5);
      _pair(f, 1, 2);
      _pair(f, 3, 4);
    },
  );

  test('same display name and same path on different instances never identify the same source', () async {
    final a = await _fixture();
    final b = await _fixture();
    final first = await a.open();
    final second = await b.open();
    expect(first.text, second.text);
    expect(a.files.binding, isNot(same(b.files.binding)));
    expect(a.events.first.attempt, isNot(same(b.events.first.attempt)));
    await first.save('only A');
    expect(await b.file.readAsString(), second.text);
    expect(a.kinds, [_opening, _opened, _saving, _changed]);
    expect(b.kinds, [_opening, _opened]);
    _pair(a, 2, 3);
    _pair(b, 0, 1);
  });

  test('stopping observation during read prevents late reporting, not the real read', () async {
    final f = await _fixture();
    final doc = await _during(
      f,
      f.open,
      onRead: () async {
        f.files.stopObserving();
        f.files.stopObserving();
      },
    );
    expect(doc.text, await f.file.readAsString());
    expect(f.kinds, [_opening, _stopped]);
    expect(f.events.last.attempt, isNull);
    expect(f.events.first.binding.active, isFalse);
    await f.open();
    expect(f.kinds, [_opening, _stopped]);
  });

  test('stopping observation during replacement cannot claim the old commit in a new fixture', () async {
    final a = await _fixture();
    final b = await _fixture();
    final original = await a.open();
    a.events.clear();
    final actual = await _during(
      a,
      () => original.save('committed'),
      beforeRename: (_) async {
        a.files.stopObserving();
        await b.open();
      },
    );
    expect(actual.text, 'committed');
    expect(await a.file.readAsString(), 'committed');
    expect(a.kinds, [_saving, _stopped]);
    expect(b.kinds, [_opening, _opened]);
    expect(a.files.binding.active, isFalse);
    expect(b.files.binding.active, isTrue);
  });

  test('sync and async diagnostic errors cannot change successful or failed file operations', () async {
    final seen = <FixtureSignalKind>[];
    final f = await _fixture(
      listener: (event) {
        seen.add(event.kind);
        if (event.kind == _opening || event.kind == _saving) {
          throw StateError('sync observer');
        }
        return Future<void>.error(StateError('async observer'));
      },
    );
    final doc = await f.open();
    await doc.save('committed');
    await expectLater(
      doc.save('cannot reuse'),
      throwsA(WorkspaceFault.conflict),
    );
    await Future<void>.value();
    expect(await f.file.readAsString(), 'committed');
    expect(seen, [_opening, _opened, _saving, _changed, _saving, _noCommit]);
  });

  test('a late exception after replacement is inconclusive, never an invented success or rollback', () async {
    final f = await _fixture();
    final doc = await f.open();
    final failure = StateError('after the actual replacement');
    f.events.clear();
    await expectLater(
      _during(
        f,
        () => doc.save('bytes replaced'),
        afterRename: () async {
          expect(await f.file.readAsString(), 'bytes replaced');
          throw failure;
        },
      ),
      throwsA(same(failure)),
    );
    expect(await f.file.readAsString(), 'bytes replaced');
    expect(f.kinds, [_saving, _noCommit]);
    expect((await f.open()).text, 'bytes replaced');
    expect(f.kinds, [_saving, _noCommit, _opening, _opened]);
  });

  test(
    'a link denial or oversized source never produces positive evidence',
    () async {
      final f = await _fixture();
      final alias = Link('${f.root.path}/fixture-link');
      await alias.create(f.file.path);
      await expectLater(
        f.files.open(_project, 'fixture-link'),
        throwsA(WorkspaceFault.denied),
      );
      await f.file.writeAsBytes(Uint8List(4 * 1024 * 1024 + 1), flush: true);
      await expectLater(f.open(), throwsA(WorkspaceFault.limit));
      expect(f.kinds, [_opening, _noRead, _opening, _noRead]);
    },
  );

  test('an unfinished observer cannot hold a file and its late work sees a stopped binding', () async {
    final gate = Completer<void>();
    final delayed = <FixtureSignal>[];
    final ran = Completer<void>();
    final f = await _fixture(
      listener: (event) async {
        if (event.kind != _opened) return;
        await gate.future;
        delayed.add(event);
        ran.complete();
      },
    );
    try {
      final doc = await f.open().timeout(const Duration(seconds: 10));
      await doc.save('ready').timeout(const Duration(seconds: 10));
      expect(delayed, isEmpty);
      f.files.stopObserving();
    } finally {
      gate.complete();
    }
    await ran.future.timeout(const Duration(seconds: 10));
    expect(delayed.single.binding.active, isFalse);
    expect(await f.file.readAsString(), 'ready');
  });
}

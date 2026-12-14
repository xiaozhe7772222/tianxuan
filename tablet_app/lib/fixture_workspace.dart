import 'dart:convert';
import 'dart:io';

import 'package:tianxuan_flutter_ui/tianxuan_flutter_ui.dart';

/// Preview fixture confined to an application-owned directory.
final class FixtureWorkspace implements WorkspaceFiles {
  FixtureWorkspace._(this._root);
  final Directory _root;
  final Set<String> _inFlight = {};
  // Only successful replacements by this instance create a new identity.
  // External changes still require both on-disk comparisons below.
  final Map<String, Object> _revisions = {};
  static const project = '示例工作区';

  /// Isolated fresh fixture for tests.
  static Future<FixtureWorkspace> create() async {
    final root = await Directory.systemTemp.createTemp('tianxuan-ide-preview-');
    return _prepare(root);
  }

  /// Reopens the same private example after the Android process restarts.
  static Future<FixtureWorkspace> openPrivate(Directory appFiles) =>
      _prepare(Directory('${appFiles.path}/tianxuan-preview-workspace'));

  static Future<FixtureWorkspace> _prepare(Directory root) async {
    await root.create(recursive: true);
    final layout = Directory('${root.path}/src');
    await layout.create();
    final readme = File('${root.path}/README.md');
    if (!await readme.exists()) {
      await readme.writeAsString(
        '# 天玄 IDE 迁移预览\n\n在这一份隔离的示例里编辑、保存、重新打开文件。不会修改现有天玄。\n',
        flush: true,
      );
    }
    final main = File('${layout.path}/main.rs');
    if (!await main.exists()) {
      await main.writeAsString(
        'fn main() {\n    println!("TianXuan IDE preview");\n}\n',
        flush: true,
      );
    }
    return FixtureWorkspace._(Directory(await root.resolveSymbolicLinks()));
  }

  Future<String> _checkedPath(String name, String relative) async {
    if (name != project) throw WorkspaceFault.denied;
    if (relative.isEmpty) return _root.path;
    if (RegExp(r'^[A-Za-z]:').hasMatch(relative)) {
      throw WorkspaceFault.invalidPath;
    }
    var current = _root.path;
    for (final part in relative.split('/')) {
      if (part.isEmpty ||
          part == '.' ||
          part == '..' ||
          RegExp(r'[/\\\x00-\x1f\x7f]').hasMatch(part)) {
        throw WorkspaceFault.invalidPath;
      }
      current += '/$part';
      if (await FileSystemEntity.type(current, followLinks: false) ==
          FileSystemEntityType.link) {
        throw WorkspaceFault.denied;
      }
    }
    final resolved = await File(current).resolveSymbolicLinks();
    if (!resolved.startsWith('${_root.path}/')) throw WorkspaceFault.denied;
    return resolved;
  }

  @override
  Future<DirectorySnapshot> list(String name, String directory) async {
    final path = await _checkedPath(name, directory);
    final entries = <WorkspaceEntry>[];
    var limited = false;
    await for (final e in Directory(path).list(followLinks: false)) {
      if (e is Link || e.path.split('/').last.startsWith('.tx-save-')) continue;
      if (entries.length == 1000) {
        limited = true;
        break;
      }
      entries.add(
        WorkspaceEntry(e.path.split('/').last, isDirectory: e is Directory),
      );
    }
    entries.sort((a, b) {
      if (a.isDirectory != b.isDirectory) return a.isDirectory ? -1 : 1;
      return a.name.compareTo(b.name);
    });
    return DirectorySnapshot(entries, limited: limited);
  }

  @override
  Future<WorkspaceDocument> open(String name, String relativePath) async {
    if (relativePath.isEmpty) throw WorkspaceFault.invalidPath;
    final path = await _checkedPath(name, relativePath);
    final revision = _revisions[relativePath];
    final file = File(path);
    if (await file.length() > 4 * 1024 * 1024) throw WorkspaceFault.limit;
    final bytes = await file.readAsBytes();
    if (bytes.length > 4 * 1024 * 1024) throw WorkspaceFault.limit;
    // Do not label bytes from a pending read with a later commit's identity.
    if (!identical(_revisions[relativePath], revision)) {
      throw WorkspaceFault.conflict;
    }
    try {
      // Dart's strict UTF-8 decoder consumes one leading BOM. Keep it as
      // editable text so save, reopen, and both conflict checks see the same bytes.
      final decoded = utf8.decode(bytes);
      final hasBom =
          bytes.length >= 3 &&
          bytes[0] == 0xef &&
          bytes[1] == 0xbb &&
          bytes[2] == 0xbf;
      final text = hasBom ? '\uFEFF$decoded' : decoded;
      return _FixtureDocument(this, relativePath, text, revision);
    } on FormatException {
      throw WorkspaceFault.nonText;
    }
  }

  Future<WorkspaceDocument> _save(
    String relativePath,
    String expected,
    Object? expectedRevision,
    String text,
  ) async {
    final fault = checkWorkspaceText(text);
    if (fault != null) throw fault;
    if (!identical(_revisions[relativePath], expectedRevision) ||
        !_inFlight.add(relativePath)) {
      throw WorkspaceFault.conflict;
    }
    Directory? staging;
    try {
      final current = await open(project, relativePath);
      if (current.text != expected) throw WorkspaceFault.conflict;
      final path = await _checkedPath(project, relativePath);
      staging = await Directory(File(path).parent.path).createTemp('.tx-save-');
      final temp = File('${staging.path}/payload');
      await temp.writeAsString(text, flush: true);
      if ((await open(project, relativePath)).text != expected) {
        throw WorkspaceFault.conflict;
      }
      await temp.rename(path);
      final revision = Object();
      _revisions[relativePath] = revision;
      return _FixtureDocument(this, relativePath, text, revision);
    } finally {
      _inFlight.remove(relativePath);
      if (staging != null) {
        try {
          final temp = File('${staging.path}/payload');
          if (await temp.exists()) await temp.delete();
          await staging.delete();
        } on FileSystemException {
          // Cleanup must not turn a successful save into a misleading failure.
        }
      }
    }
  }
}

final class _FixtureDocument implements WorkspaceDocument {
  const _FixtureDocument(this.owner, this.path, this.text, this.revision);
  final Object? revision;
  final FixtureWorkspace owner;
  final String path;
  @override
  final String text;

  @override
  Future<WorkspaceDocument> save(String text) =>
      owner._save(path, this.text, revision, text);
}

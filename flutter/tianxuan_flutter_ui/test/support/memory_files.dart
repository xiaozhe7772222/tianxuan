import 'dart:async';

import 'package:tianxuan_flutter_ui/tianxuan_flutter_ui.dart';

/// Test fixture only; a production bridge checks registration and file identity.
final class MemoryFiles implements WorkspaceFiles {
  final data = <String, String>{
    'a.txt': 'alpha',
    'b.txt': 'beta',
    'src/main.dart': 'void main() {}',
  };
  int reads = 0;
  int writes = 0;
  Completer<void>? writeGate;
  WorkspaceFault? nextFault;
  final lists = <Completer<DirectorySnapshot>>[];
  final opens = <Completer<WorkspaceDocument>>[];
  bool delayLists = false;
  bool delayOpens = false;
  final projects = <String>{};

  @override
  Future<DirectorySnapshot> list(String project, String directory) async {
    projects.add(project);
    if (delayLists) {
      final request = Completer<DirectorySnapshot>();
      lists.add(request);
      return request.future;
    }
    return DirectorySnapshot(
      directory.isEmpty
          ? const [
              WorkspaceEntry('src', isDirectory: true),
              WorkspaceEntry('a.txt'),
              WorkspaceEntry('b.txt'),
            ]
          : const [WorkspaceEntry('main.dart')],
    );
  }

  @override
  Future<WorkspaceDocument> open(String project, String relativePath) async {
    projects.add(project);
    reads++;
    if (delayOpens) {
      final request = Completer<WorkspaceDocument>();
      opens.add(request);
      return request.future;
    }
    final value = data[relativePath];
    if (value == null) throw StateError('redact-this-host-error');
    return MemoryDocument(this, relativePath, value);
  }
}

final class MemoryDocument implements WorkspaceDocument {
  MemoryDocument(this.files, this.path, this.text);

  final MemoryFiles files;
  final String path;
  @override
  final String text;

  @override
  Future<WorkspaceDocument> save(String content) async {
    files.writes++;
    if (files.writeGate != null) await files.writeGate!.future;
    final fault = files.nextFault;
    files.nextFault = null;
    if (fault != null) throw fault;
    if (files.data[path] != text) throw WorkspaceFault.conflict;
    files.data[path] = content;
    return MemoryDocument(files, path, content);
  }
}

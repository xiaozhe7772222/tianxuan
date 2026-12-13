import 'package:flutter/widgets.dart';

import 'syntax_editing.dart';

/// Host keeps registration checks, path canonicalization, and file identities.
abstract interface class WorkspaceFiles {
  Future<DirectorySnapshot> list(String project, String directory);
  Future<WorkspaceDocument> open(String project, String relativePath);
}

/// Each save must revalidate the project and file, commit atomically, and return
/// a new version. Do not replace this capability with a raw path write.
abstract interface class WorkspaceDocument {
  String get text;
  Future<WorkspaceDocument> save(String text);
}

enum WorkspaceFault {
  conflict('文件或项目已变更。请先复制草稿，再重新打开文件。'),
  limit('文件超过 4 MiB 的 UTF-8 限制。'),
  nonText('无法作为 UTF-8 文本打开或保存。'),
  denied('没有访问权限，请检查项目授权。'),
  invalidPath('项目相对路径无效。'),
  listing('无法读取目录，请重试。'),
  opening('无法打开文件，请重试。'),
  writing('保存失败，草稿仍在。');

  const WorkspaceFault(this.message);
  final String message;
}

class WorkspaceEntry {
  const WorkspaceEntry(this.name, {this.isDirectory = false});

  /// A single name, never a full path. Preserve spaces and dotfiles exactly.
  final String name;
  final bool isDirectory;
}

class DirectorySnapshot {
  DirectorySnapshot(Iterable<WorkspaceEntry> entries, {this.limited = false})
    : entries = List.unmodifiable(entries);
  final List<WorkspaceEntry> entries;
  final bool limited;
}

bool _validSegment(String value) =>
    value.isNotEmpty &&
    value != '.' &&
    value != '..' &&
    !value.contains(RegExp(r'[/\\\x00-\x1f\x7f]'));

bool _validRelative(String value) =>
    !RegExp(r'^[A-Za-z]:').hasMatch(value) &&
    value.split('/').every(_validSegment);

/// Limit UTF-8 before calling a host writer without allocating another full-size
/// buffer. The platform must enforce its own limit before returning a document.
WorkspaceFault? checkWorkspaceText(String text) {
  const max = 4 * 1024 * 1024;
  if (text.length > max) return WorkspaceFault.limit;
  var bytes = 0;
  for (var i = 0; i < text.length; i++) {
    final c = text.codeUnitAt(i);
    if (c < 0x80) {
      bytes++;
    } else if (c < 0x800) {
      bytes += 2;
    } else if (c < 0xd800 || c >= 0xe000) {
      bytes += 3;
    } else {
      if (c >= 0xdc00 || ++i == text.length) return WorkspaceFault.nonText;
      final trail = text.codeUnitAt(i);
      if (trail < 0xdc00 || trail >= 0xe000) return WorkspaceFault.nonText;
      bytes += 4;
    }
    if (bytes > max) return WorkspaceFault.limit;
  }
  return null;
}

class EditorBuffer {
  EditorBuffer._(this.path) : text = SyntaxEditingController(path);
  final String path;
  String get name => path.split('/').last;
  final TextEditingController text;
  WorkspaceDocument? _base;
  WorkspaceFault? _fault;
  bool _saving = false;
  bool _dirty = false;
  bool _wrap = false;
  double _font = defaultFont;
  static const double minFont = 10;
  static const double defaultFont = 13;
  static const double maxFont = 28;

  /// In-memory base of the current host version, not an assertion about disk.
  String? get savedText => _base?.text;
  bool get wrap => _wrap;
  double get font => _font;
  bool get ready => _base != null;
  bool get dirty => _dirty;
  bool get saving => _saving;
  WorkspaceFault? get fault => _fault;
}

/// Create one controller per registered project, outside the widget tree.
/// Reuse it across navigation and rotation to preserve drafts in memory.
class WorkspaceController extends ChangeNotifier {
  WorkspaceController({required this.project, required this.files}) {
    if (!_validSegment(project) || project.trim().isEmpty) {
      throw ArgumentError('Invalid project name');
    }
  }

  final String project;
  final WorkspaceFiles files;
  final _tabs = <String, EditorBuffer>{};
  bool _disposed = false;
  String? _selected;
  int _listing = 0;
  bool _loading = false;
  String _directory = '';
  DirectorySnapshot? _snapshot;
  WorkspaceFault? _listFault;

  EditorBuffer? get current => _tabs[_selected];
  List<EditorBuffer> get tabs => List.unmodifiable(_tabs.values);
  String get directory => _directory;
  bool get hasListed => _listing > 0;
  bool get loading => _loading;
  DirectorySnapshot? get snapshot => _snapshot;
  WorkspaceFault? get listFault => _listFault;
  bool get hasUnsaved => _tabs.values.any((b) => b.dirty || b.saving);
  bool get writing => _tabs.values.any((b) => b.saving);

  Future<void> refresh() => browse(_directory);

  Future<void> up() {
    final end = _directory.lastIndexOf('/');
    return browse(end < 0 ? '' : _directory.substring(0, end));
  }

  String childPath(WorkspaceEntry entry) {
    if (!_validSegment(entry.name)) throw WorkspaceFault.invalidPath;
    return _directory.isEmpty ? entry.name : _directory + '/' + entry.name;
  }

  Future<void> browse(String directory) async {
    if (_disposed) return;
    if (directory.isNotEmpty && !_validRelative(directory)) {
      throw WorkspaceFault.invalidPath;
    }
    final ticket = ++_listing;
    _directory = directory;
    _loading = true;
    _snapshot = null;
    _listFault = null;
    notifyListeners();
    try {
      final result = await files.list(project, directory);
      if (_disposed || ticket != _listing) return;
      final names = <String>{};
      for (final entry in result.entries) {
        if (!_validSegment(entry.name) ||
            !_validRelative(childPath(entry)) ||
            !names.add(entry.name)) {
          throw WorkspaceFault.invalidPath;
        }
      }
      _snapshot = result;
    } catch (e) {
      if (_disposed || ticket != _listing) return;
      _listFault = e is WorkspaceFault ? e : WorkspaceFault.listing;
    } finally {
      if (!_disposed && ticket == _listing) {
        _loading = false;
        notifyListeners();
      }
    }
  }

  bool _owns(EditorBuffer buffer) =>
      !_disposed && identical(_tabs[buffer.path], buffer);

  void setEditorFont(EditorBuffer buffer, double size) {
    if (!_owns(buffer) || !size.isFinite) return;
    final next = size.clamp(EditorBuffer.minFont, EditorBuffer.maxFont);
    if (buffer._font == next) return;
    buffer._font = next;
    notifyListeners();
  }

  void toggleEditorWrap(EditorBuffer buffer) {
    if (!_owns(buffer)) return;
    buffer._wrap = !buffer._wrap;
    notifyListeners();
  }

  void select(EditorBuffer buffer) {
    if (!_owns(buffer) || _selected == buffer.path) return;
    _selected = buffer.path;
    notifyListeners();
  }

  Future<void> open(String path) async {
    if (_disposed) return;
    if (!_validRelative(path)) throw WorkspaceFault.invalidPath;
    final existing = _tabs[path];
    if (existing != null) {
      select(existing);
      // Re-entry must not overwrite a draft or trigger duplicate pending reads.
      if (existing.ready || existing.fault == null) return;
      _tabs.remove(path);
      existing.text.dispose();
    }
    final buffer = EditorBuffer._(path);
    _tabs[path] = buffer;
    _selected = path;
    notifyListeners();
    try {
      final document = await files.open(project, path);
      if (!_owns(buffer)) return;
      final fault = checkWorkspaceText(document.text);
      if (fault != null) throw fault;
      buffer._base = document;
      buffer.text.value = TextEditingValue(
        text: document.text,
        selection: TextSelection.collapsed(offset: document.text.length),
      );
      buffer.text.addListener(() {
        if (!_owns(buffer)) return;
        final dirty = buffer.text.text != buffer._base!.text;
        if (dirty == buffer._dirty) return;
        buffer._dirty = dirty;
        notifyListeners();
      });
    } catch (e) {
      if (!_owns(buffer)) return;
      buffer._fault = e is WorkspaceFault ? e : WorkspaceFault.opening;
    }
    if (_owns(buffer)) notifyListeners();
  }

  /// True only when the live draft matches the newly committed snapshot.
  Future<bool> save(EditorBuffer buffer) async {
    if (!_owns(buffer) || !buffer.ready || buffer.saving) return false;
    if (!buffer.dirty) return true;
    final snapshot = buffer.text.text;
    final fault = checkWorkspaceText(snapshot);
    if (fault != null) {
      buffer._fault = fault;
      notifyListeners();
      return false;
    }
    buffer._saving = true;
    buffer._fault = null;
    notifyListeners();
    try {
      final next = await buffer._base!.save(snapshot);
      if (!_owns(buffer)) return false;
      if (next.text != snapshot) throw WorkspaceFault.conflict;
      buffer._base = next;
      buffer._dirty = buffer.text.text != snapshot;
      return !buffer.dirty;
    } catch (e) {
      if (_owns(buffer)) {
        buffer._fault = e is WorkspaceFault ? e : WorkspaceFault.writing;
      }
      return false;
    } finally {
      if (_owns(buffer)) {
        buffer._saving = false;
        notifyListeners();
      }
    }
  }

  /// Closing mid-write is blocked. A stale close cannot affect a new buffer
  /// with the same path. Only explicit confirmation may discard changes.
  bool close(EditorBuffer buffer, {bool discard = false}) {
    if (!_owns(buffer) || buffer.saving || (buffer.dirty && !discard)) {
      return false;
    }
    _tabs.remove(buffer.path);
    if (_selected == buffer.path) {
      _selected = _tabs.isEmpty ? null : _tabs.keys.last;
    }
    buffer.text.dispose();
    notifyListeners();
    return true;
  }

  @override
  void dispose() {
    _disposed = true;
    for (final buffer in _tabs.values) {
      buffer.text.dispose();
    }
    _tabs.clear();
    super.dispose();
  }
}

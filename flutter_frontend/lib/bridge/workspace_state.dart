import 'package:flutter/foundation.dart';

/// Host-local paths, Room rows and permissions are intentionally not modeled here.
@immutable
class WorkspaceProject {
  const WorkspaceProject._(this.id, this.name, this.type, this.shared);
  final String id;
  final String name;
  final String type;
  final bool shared;

  String get typeLabel => switch (type) {
    'ANDROID' => 'Android',
    'FLUTTER' => 'Flutter',
    'REVERSE' => 'APK',
    _ => '通用',
  };

  factory WorkspaceProject._read(Object? raw) {
    final m = _map(raw);
    return WorkspaceProject._(
      _token(m['id']),
      _label(m['name']),
      m['type'] as String,
      m['shared'] as bool,
    );
  }
}

@immutable
class WorkspaceEntry {
  const WorkspaceEntry._(this.id, this.name, this.isDirectory, this.sizeBytes);
  final String id;
  final String name;
  final bool isDirectory;
  final int sizeBytes;

  factory WorkspaceEntry._read(Object? raw) {
    final m = _map(raw);
    return WorkspaceEntry._(
      _token(m['id']),
      _label(m['name']),
      m['directory'] as bool,
      _count(m['bytes']),
    );
  }
}

@immutable
class WorkspacePreview {
  const WorkspacePreview._(this.id, this.name, this.text);
  final String id;
  final String name;
  final String text;

  factory WorkspacePreview._read(Object? raw) {
    final m = _map(raw);
    return WorkspacePreview._(
      _token(m['id']),
      _label(m['name']),
      m['text'] as String,
    );
  }
}

@immutable
class WorkspaceState {
  const WorkspaceState._({
    this.session = '',
    this.revision = 0,
    this.projects = const [],
    this.project,
    this.folders = const [],
    this.entries = const [],
    this.preview,
    this.page = 0,
    this.hasNext = false,
    this.busy = false,
    this.errorCode,
  });

  static const loading = WorkspaceState._(busy: true);
  final String session;
  final int revision;
  final List<WorkspaceProject> projects;
  final WorkspaceProject? project;
  final List<String> folders;
  final List<WorkspaceEntry> entries;
  final WorkspacePreview? preview;
  final int page;
  final bool hasNext;
  final bool busy;
  final String? errorCode;

  bool get canGoBack => project != null;
  String? get error => switch (errorCode) {
    null => null,
    'CONFLICT' => '文件已在别处修改。请先复制草稿，返回后重新打开。',
    'LIMIT' => '仅支持 4 MiB 以内的 UTF-8 文本。',
    'STALE' => '列表或文件已变化，请刷新后重试。',
    'CHANGED' => '原项目已不可用，请重新选择。',
    'ACCESS' => '共享存储权限不足，请在原工作台检查权限。',
    'READ' => '无法打开。请检查文件是否可读、是否为 UTF-8 文本。',
    'WRITE' => '未能保存，请检查文本和写入权限。草稿仍在。',
    'INTERRUPTED' => '保存回执中断，请核对原文件。草稿仍在。',
    'INACTIVE' => '工作台尚未就绪，请稍后重试。',
    _ => '工作区暂时不可用，请刷新重试。',
  };

  WorkspaceState status({required bool busy, String? errorCode}) =>
      WorkspaceState._(
        session: session,
        revision: revision,
        projects: projects,
        project: project,
        folders: folders,
        entries: entries,
        preview: preview,
        page: page,
        hasNext: hasNext,
        busy: busy,
        errorCode: errorCode,
      );

  factory WorkspaceState.decode(Object? raw) {
    final m = _map(raw);
    if (m['v'] is! int || m['v'] != 1) throw const FormatException();
    final session = _token(m['session']);
    final revision = _count(m['revision']);
    final projects = _list(m['projects'], WorkspaceProject._read);
    final entries = _list(m['entries'], WorkspaceEntry._read);
    final selected = m['selectedId'] == null ? null : _token(m['selectedId']);
    final project = selected == null
        ? null
        : projects.singleWhere((p) => p.id == selected);
    final folders = _list(m['folders'], _label);
    final preview = m['preview'] == null
        ? null
        : WorkspacePreview._read(m['preview']);
    final page = _count(m['page']);
    final next = m['hasNext'] as bool;
    if (revision == 0 ||
        entries.length > 128 ||
        projects.map((e) => e.id).toSet().length != projects.length ||
        entries.map((e) => e.id).toSet().length != entries.length ||
        (preview != null && (entries.isNotEmpty || next)) ||
        (project == null &&
            (preview != null ||
                entries.isNotEmpty ||
                folders.isNotEmpty ||
                next ||
                page > 0))) {
      throw const FormatException();
    }
    return WorkspaceState._(
      session: session,
      revision: revision,
      projects: projects,
      project: project,
      folders: folders,
      entries: entries,
      preview: preview,
      page: page,
      hasNext: next,
      errorCode: m['error'] as String?,
    );
  }
}

Map<Object?, Object?> _map(Object? raw) => raw as Map<Object?, Object?>;
List<T> _list<T>(Object? raw, T Function(Object?) decode) =>
    List<T>.unmodifiable((raw as List<Object?>).map(decode));

final _id = RegExp(
  r'^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$',
);
String _token(Object? raw) {
  if (raw is! String || raw.length != 36 || !_id.hasMatch(raw)) {
    throw const FormatException();
  }
  return raw;
}

String _label(Object? raw) {
  if (raw is! String ||
      raw.isEmpty ||
      raw == '.' ||
      raw == '..' ||
      raw.contains('/') ||
      raw.contains('\\')) {
    throw const FormatException();
  }
  return raw;
}

int _count(Object? raw) {
  if (raw is! int || raw < 0) throw const FormatException();
  return raw;
}

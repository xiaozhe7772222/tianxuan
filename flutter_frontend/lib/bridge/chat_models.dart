/// Typed, immutable projections. No message text is interpreted as commands,
/// navigation, Markdown actions or HTML.
typedef DeskMap = Map<Object?, Object?>;

enum DeskPane { sessions, transcript, documents, workflows }

enum SessionState { idle, running, waitingApproval, completed, failed }

enum Speaker { user, assistant }

enum GraphState {
  idle,
  pending,
  running,
  streaming,
  waitingApproval,
  success,
  failed,
  skipped,
  cancelled,
}

enum NodeKind {
  trigger,
  bashCommand,
  processService,
  agentInference,
  subagentDelegate,
  tianxuanBuild,
  conditionBranch,
  humanApproval,
  hostAction,
  delay,
  setVariable,
  terminalOutput,
}

Never _bad() => throw const FormatException('Unexpected presentation data');

extension ReadDeskMap on DeskMap {
  String string(String field, {int limit = 200}) {
    final value = this[field];
    return value is String && value.length <= limit ? value : _bad();
  }

  int count(String field) {
    final value = this[field];
    return value is int && value >= 0 ? value : _bad();
  }

  double coordinate(String field) {
    final value = this[field];
    return value is num && value >= 0 && value <= 100000
        ? value.toDouble()
        : _bad();
  }

  List<T> itemsOf<T>(
    T Function(DeskMap) read,
    int limit, [
    String field = 'items',
  ]) {
    final value = this[field];
    if (value is! List || value.length > limit) _bad();
    return List<T>.unmodifiable(value.map((it) => read(it as DeskMap)));
  }

  T enumOf<T extends Enum>(String field, List<T> values) {
    final name = string(field).replaceAll('_', '').toLowerCase();
    return values.firstWhere((value) => value.name.toLowerCase() == name);
  }

  String get id {
    final id = string('id', limit: 128);
    return id.isNotEmpty ? id : _bad();
  }
}

abstract interface class DeskItem {
  String get id;
  String get title;
}

final class SessionItem implements DeskItem {
  SessionItem.read(DeskMap map)
    : id = map.id,
      title = map.string('title'),
      updated = map.count('updated'),
      state = map.enumOf('state', SessionState.values);
  @override
  final String id;
  @override
  final String title;
  final int updated;
  final SessionState state;
}

final class DeskSelection<T extends DeskItem> {
  DeskSelection.read(DeskMap map, T Function(DeskMap) parse, int limit)
    : items = map.itemsOf(parse, limit),
      total = map.count('total') {
    if (items.length > total ||
        items.map((e) => e.id).toSet().length != items.length)
      _bad();
    selected = items.where((row) => row.id == map['selected']).firstOrNull;
    if (items.isNotEmpty != (selected != null)) _bad();
  }
  final List<T> items;
  late final T? selected;
  final int total;
}

final class Excerpt {
  Excerpt.read(DeskMap map)
    : title = map.string('title'),
      index = map.count('index'),
      text = map.string('excerpt', limit: 1601);
  final String title;
  final int index;
  final String text;
}

final class ChatLine {
  ChatLine.read(DeskMap map)
    : speaker = Speaker.values.byName(map.string('role')),
      text = map.string('text', limit: 8193),
      sources = map.itemsOf(Excerpt.read, 3, 'citations');
  final Speaker speaker;
  final String text;
  final List<Excerpt> sources;
}

final class Transcript {
  Transcript.read(DeskMap map)
    : owner = map.string('owner', limit: 128),
      lines = map.itemsOf(ChatLine.read, 100),
      limited = map['limited'] as bool;
  final String owner;
  final List<ChatLine> lines;
  final bool limited;
}

final class LocalBook implements DeskItem {
  LocalBook.read(DeskMap map)
    : id = map.id,
      title = map.string('title'),
      chunks = map.count('chunks');
  @override
  final String id;
  @override
  final String title;
  final int chunks;
}

final class DocumentIndex {
  DocumentIndex.read(DeskMap map)
    : revision = map.count('revision'),
      total = map.count('total'),
      items = map.itemsOf(LocalBook.read, 160) {
    if (items.length > total ||
        items.map((e) => e.id).toSet().length != items.length)
      _bad();
  }
  final int revision;
  final int total;
  final List<LocalBook> items;
}

final class WorkflowItem implements DeskItem {
  WorkflowItem.read(DeskMap map)
    : id = map.id,
      title = map.string('title'),
      builtin = map['builtin'] as bool,
      count = map.count('count'),
      active = map.count('active'),
      pending = map.count('pending') {
    if (pending > active) _bad();
  }
  @override
  final String id;
  @override
  final String title;
  final bool builtin;
  final int count;
  final int active;
  final int pending;
}

final class GraphNode {
  GraphNode.read(DeskMap map)
    : title = map.string('title'),
      kind = map.enumOf('type', NodeKind.values),
      x = map.coordinate('x'),
      y = map.coordinate('y'),
      state = map['state'] == null
          ? null
          : map.enumOf('state', GraphState.values);
  final String title;
  final NodeKind kind;
  final double x;
  final double y;
  final GraphState? state;
}

final class FlowGraph {
  FlowGraph.read(DeskMap map)
    : nodes = map.itemsOf(GraphNode.read, 160, 'nodes') {
    final raw = map['edges'] as List;
    if (raw.length > 512) _bad();
    edges = List<(int, int)>.unmodifiable(
      raw.map((edge) {
        if (edge case [int from, int to]) {
          if (from < 0 || to < 0 || from >= nodes.length || to >= nodes.length)
            _bad();
          return (from, to);
        }
        return _bad();
      }),
    );
  }
  final List<GraphNode> nodes;
  late final List<(int, int)> edges;
}

final class WorkflowIndex {
  WorkflowIndex.read(DeskMap map)
    : catalog = DeskSelection.read(map, WorkflowItem.read, 100),
      graph = map['graph'] == null
          ? null
          : FlowGraph.read(map['graph'] as DeskMap) {
    if (graph != null && graph!.nodes.length != catalog.selected?.count) _bad();
  }
  final DeskSelection<WorkflowItem> catalog;
  final FlowGraph? graph;
}

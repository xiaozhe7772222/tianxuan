import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';

const _channel = 'top.wkbin.tianxuan.front/browser';
const browserViewType = '$_channel-view';
typedef _Data = Map<Object?, Object?>;

@immutable
class BrowserTab {
  const BrowserTab(this.key, this.origin);

  final int key;
  final String? origin;

  String get label {
    final address = origin;
    if (address == 'https://newtab.tianxuan.app') return '天玄起始页';
    if (address == 'about:blank') return '空白页';
    return address?.replaceFirst(RegExp(r'^https?://'), '') ?? '网页';
  }

  static BrowserTab _parse(_Data data) {
    final key = data['key'] as int;
    final origin = data['origin'] as String?;
    if (key <= 0) throw const FormatException();
    if (origin != null && origin != 'about:blank') {
      final value = Uri.tryParse(origin);
      if (origin.length > 280 ||
          value == null ||
          !const {'https', 'http'}.contains(value.scheme) ||
          value.host.isEmpty ||
          value.hasQuery ||
          value.hasFragment ||
          value.path.isNotEmpty ||
          value.userInfo.isNotEmpty ||
          origin.contains('@')) {
        throw const FormatException();
      }
    }
    return BrowserTab(key, origin);
  }
}

@immutable
class BrowserState {
  const BrowserState._({
    required this.view,
    required this.status,
    required this.active,
    required this.tabs,
    required this.canBack,
    required this.canForward,
    required this.canInspectHome,
    required this.progress,
  });

  final int view;
  final String status;
  final int active;
  final List<BrowserTab> tabs;
  final bool canBack;
  final bool canForward;
  final bool canInspectHome;
  final int? progress;

  BrowserTab? get selected =>
      tabs.where((tab) => tab.key == active).firstOrNull;
  bool get ready => status == 'ready';
  bool get canNavigate => ready || status == 'empty';

  static BrowserState _parse(_Data data) {
    final status = data['status'] as String;
    final view = data['view'] as int;
    final active = data['active'] as int? ?? 0;
    final items = data['tabs'] as List? ?? const [];
    final progress = data['progress'] as int?;
    if (!const {
          'detached',
          'empty',
          'unavailable',
          'ready',
          'busy',
        }.contains(status) ||
        (view < 0) != (status == 'detached') ||
        items.length > 8 ||
        progress != null && (progress < 0 || progress > 100)) {
      throw const FormatException();
    }
    final tabs = items.map((item) => BrowserTab._parse(item as _Data)).toList();
    final keys = tabs.map((tab) => tab.key).toSet();
    if (keys.length != tabs.length ||
        (status == 'ready' ? !keys.contains(active) : active != 0)) {
      throw const FormatException();
    }
    return BrowserState._(
      status: status,
      view: view,
      active: active,
      tabs: List.unmodifiable(tabs),
      canBack: data['canBack'] as bool? ?? false,
      canForward: data['canForward'] as bool? ?? false,
      canInspectHome: data['canInspectHome'] as bool? ?? false,
      progress: progress,
    );
  }
}

@immutable
class DistroReading {
  const DistroReading._(this.name, this.active, this.manager, this.bytes);
  final String name;
  final bool active;
  final String? manager;
  final int? bytes;

  static DistroReading _parse(_Data data) {
    final name = data['name'] as String;
    final manager = data['manager'] as String?;
    final bytes = data['bytes'] as int?;
    if (name.isEmpty ||
        name.length > 64 ||
        manager != null &&
            !const {
              'apk',
              'apt',
              'dnf',
              'zypper',
              'pacman',
            }.contains(manager) ||
        bytes != null && bytes < 1) {
      throw const FormatException();
    }
    return DistroReading._(name, data['active'] as bool, manager, bytes);
  }
}

@immutable
class EnvironmentState {
  const EnvironmentState._({
    required this.phase,
    required this.mode,
    required this.distros,
    required this.downloadPercent,
    required this.notifications,
    required this.overlay,
    required this.batteryExempt,
  });

  final String phase;
  final String? mode;
  final List<DistroReading> distros;
  final int? downloadPercent;
  final bool? notifications;
  final bool? overlay;
  final bool? batteryExempt;

  static EnvironmentState _parse(_Data data) {
    final phase = data['phase'] as String;
    final mode = data['mode'] as String?;
    final percent = data['downloadPercent'] as int?;
    if (!const {'idle', 'initializing', 'ready', 'error'}.contains(phase) ||
        mode != null && !const {'PROOT', 'ROOT', 'SHIZUKU'}.contains(mode) ||
        percent != null &&
            (phase != 'initializing' || percent < 0 || percent > 100)) {
      throw const FormatException();
    }
    return EnvironmentState._(
      phase: phase,
      mode: mode,
      distros: List.unmodifiable(
        (data['distros'] as List).map((d) => DistroReading._parse(d as _Data)),
      ),
      downloadPercent: percent,
      notifications: data['notifications'] as bool?,
      overlay: data['overlay'] as bool?,
      batteryExempt: data['batteryExempt'] as bool?,
    );
  }
}

/// Own once per Flutter engine. Widgets listen to the same immutable projections.
class BrowserController extends ChangeNotifier {
  static const _events = EventChannel('$_channel-events');
  static const _methods = MethodChannel(_channel);
  StreamSubscription<Object?>? _subscription;
  BrowserState? _page;
  EnvironmentState? _environment;
  bool _disposed = false;
  bool _offline = false;
  bool _pending = false;
  int _generation = 0;

  BrowserState? get page => _page;
  EnvironmentState? get environment => _environment;
  bool get offline => _offline;
  bool get pending => _pending;

  void start() {
    if (_disposed || _subscription != null) return;
    final generation = ++_generation;
    void stop() {
      if (_disposed || generation != _generation) return;
      _generation++; // A rejected stream must not revive on a later valid frame.
      _page = null;
      _environment = null;
      _offline = true;
      notifyListeners();
    }

    _subscription = _events
        .receiveBroadcastStream(const {'v': 1})
        .listen(
          (event) {
            if (_disposed || generation != _generation) return;
            try {
              if (event is! _Data || event['v'] != 1)
                throw const FormatException();
              switch (event['kind']) {
                case 'page':
                  _page = BrowserState._parse(event);
                case 'environment':
                  _environment = EnvironmentState._parse(event);
                default:
                  throw const FormatException();
              }
            } on Object {
              stop();
              return;
            }
            _offline = false;
            notifyListeners();
          },
          onError: (Object _) => stop(),
          onDone: stop,
        );
  }

  void retry() {
    if (_disposed || !_offline) return;
    _offline = false;
    _generation++;
    // EventChannel's broadcast cancellation uninstalls its Dart handler synchronously.
    // Queue cancel before listen on the same FIFO channel; cancel() is not a native ACK.
    unawaited(_subscription?.cancel());
    _subscription = null;
    start();
    notifyListeners();
  }

  Future<String?> refreshPermissions() => _send('refreshPermissions');
  Future<String?> open(BrowserState page, String address) =>
      _send('open', page, {'url': address});
  Future<String?> newTab(BrowserState page) => _send('newTab', page);
  Future<String?> closeTab(BrowserState page) => _send('closeTab', page);
  Future<String?> selectTab(BrowserState page, int key) =>
      _send('selectTab', page, {'target': key});
  Future<String?> back(BrowserState page) => _send('back', page);
  Future<String?> forward(BrowserState page) => _send('forward', page);
  Future<String?> refresh(BrowserState page) => _send('refresh', page);
  Future<String?> inspectHome(BrowserState page) => _send('inspectHome', page);

  /// A null response means acceptance, not successful loading.
  Future<String?> _send(
    String method, [
    BrowserState? page,
    _Data? extra,
  ]) async {
    if (_disposed || _offline) return '本机连接不可用';
    if (_pending) return '请等待上一个操作完成';
    if (page != null &&
        (page.view != _page?.view ||
            page.active != _page?.active ||
            _page?.canNavigate != true)) {
      return '页面已切换，请重试';
    }
    _pending = true;
    notifyListeners();
    try {
      final reply = await _methods
          .invokeMapMethod<Object?, Object?>(method, {
            'v': 1,
            if (page != null) ...{'view': page.view, 'active': page.active},
            ...?extra,
          })
          .timeout(const Duration(seconds: 10));
      if (reply?['v'] != 1) return '本机接口版本不匹配';
      if (method == 'inspectHome') {
        return switch (reply?['pause']) {
          'paused' => '起始页有暂停记录',
          'unconfirmed' => '未发现暂停记录，无法确认调试连接',
          _ => '无法读取本页状态',
        };
      }
      return reply?['accepted'] == true ? null : '本机未接受此操作';
    } on PlatformException catch (error) {
      return switch (error.code) {
        'bad_address' => '请输入有效的 HTTP 或 HTTPS 地址，不包含用户名或密码',
        'stale_page' => '页面已切换，请重试',
        'inactive' => '请先回到当前窗格',
        'pending' => '请等待上一个操作完成',
        _ => '无法完成操作，请检查本机状态',
      };
    } on TimeoutException {
      return '本机尚未确认，请先检查当前页面';
    } on Object {
      return '本机接口暂不可用';
    } finally {
      _pending = false;
      if (!_disposed) notifyListeners();
    }
  }

  @override
  void dispose() {
    _disposed = true;
    _generation++;
    unawaited(_subscription?.cancel());
    _subscription = null;
    _page = null;
    _environment = null;
    super.dispose();
  }
}

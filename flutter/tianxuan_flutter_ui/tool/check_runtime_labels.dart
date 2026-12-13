/// Offline label/target drift check for the exact v0.46.0 source format.
/// No app runtime dependency. A split mirror can supply XML as argument 2.
import 'dart:io';

import 'check_feature_state.dart' show blobs, require, rows;

final _signal = RegExp('root|shizuku|droidspaces', caseSensitive: false);
const _modules = ['home', 'onboarding', 'settings'];
const _locales = ['values', 'values-en'];

String _read(Directory root, String path) =>
    File(root.path + '/' + path).readAsStringSync();

Future<void> _verifyFiles(
  Directory root,
  List<String> files,
  Map<String, String> expected,
) async {
  final hashes = await blobs(root, files);
  for (final (index, file) in files.indexed) {
    require(hashes[index] == expected[file], 'v0.46.0 blob mismatch: ' + file);
  }
}

Future<void> main(List<String> args) async {
  if (args.isEmpty || args.length > 2) {
    throw ArgumentError(
      'Pass a v0.46.0 source directory and optionally a separate resource mirror.',
    );
  }
  final source = Directory(args.first);
  final xml = Directory(args.last);
  final lock = rows('docs/runtime-labels.lock.tsv', 'path\tgit_blob');
  final expected = {for (final row in lock) row[0]: row[1]};
  final inputs = <String>[];
  for (final module in _modules) {
    for (final locale in _locales) {
      final dir = 'feature/' + module + '/src/main/res/' + locale;
      for (final file in Directory(
        xml.path + '/' + dir,
      ).listSync(followLinks: false).whereType<File>()) {
        if (!file.path.endsWith('.xml')) continue;
        inputs.add(dir + '/' + file.uri.pathSegments.last);
      }
    }
  }
  inputs.sort();
  const prefix = '/src/main/java/top/wkbin/tianxuan/ui/';
  const settings =
      'feature/settings' + prefix + 'settings/search/SettingsSearchRegistry.kt';
  const nav = 'feature/navigation' + prefix + 'navigation/TianXuanNavHost.kt';
  require(
    lock.length == 18 && expected.length == 18 && inputs.length == 16,
    'Source inventory drift',
  );
  await _verifyFiles(source, [settings, nav], expected);
  await _verifyFiles(xml, inputs, expected);
  final docs = File('docs/runtime-evidence.md').readAsLinesSync();
  void requireEntry(String prefix) {
    require(
      docs.where((line) => line.startsWith(prefix)).length == 1,
      'Unmapped or duplicate row: ' + prefix,
    );
  }

  final byLocale = {for (final locale in _locales) locale: <String>{}};
  final value = RegExp(
    r'<string\s+name="([^"]+)"[^>]*>(.*?)</string>',
    dotAll: true,
  );
  for (final path in inputs) {
    final content = _read(xml, path);
    final parts = path.split('/');
    final module = parts[1];
    final locale = parts[5];
    for (final match in value.allMatches(content)) {
      if (!_signal.hasMatch(match[2]!)) continue;
      final id = match[1]!;
      final line =
          '\n'.allMatches(content.substring(0, match.start)).length + 1;
      final location = module + '/' + parts.last + ':' + line.toString();
      require(byLocale[locale]!.add(id), 'Duplicate label: ' + id);
      requireEntry('| ' + id + ' | ' + location + ' |');
    }
  }
  final first = byLocale['values']!;
  final second = byLocale['values-en']!;
  require(
    first.length == 21 && second.length == 21 && first.containsAll(second),
    'Resource name drift',
  );

  final index = _read(source, settings);
  final host = _read(source, nav);
  final items = RegExp(
    r'^        SettingsSearchItem\([\s\S]*?^        \),$',
    multiLine: true,
  ).allMatches(index).toList();
  require(items.length == 82, 'Unexpected settings search registration count');
  final selected = <String>{};
  for (final match in items) {
    final body = match[0]!;
    if (!_signal.hasMatch(body)) continue;
    final id = RegExp(r'id = "(\w+)"').allMatches(body).single[1]!;
    final target = RegExp(r'target = SettingsSearchTarget\.(\w+)')
        .allMatches(body)
        .single[1]!;
    final destination = RegExp(
      r'SettingsSearchTarget\.' + target + r'\s+->\s+settingsStack\.push\(SettingsSearchDestination, (\w+Destination)\)',
    ).allMatches(host).single[1]!;
    require(selected.add(id), 'Duplicate search id: ' + id);
    require(
      host.contains('entry<' + destination + '>'),
      'Unregistered: ' + destination,
    );
    requireEntry('| ' + id + ' | ' + target + ' | ' + destination + ' |');
  }
  require(selected.length == 7, 'Search signal count drift');
  stdout.writeln(
    '18 release blobs, 21 labels in both locales and 7 of 82 search entries with their registered destinations verified.',
  );
}

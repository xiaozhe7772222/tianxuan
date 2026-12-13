/// Offline structural check against an unmodified v0.46.0 source tree.
/// Run from the package directory: dart run tool/check_routes.dart <source>.
import 'dart:convert';
import 'dart:io';

void require(bool ok, String error) {
  if (!ok) throw StateError(error);
}

int lineOf(String text, int offset) =>
    '\n'.allMatches(text.substring(0, offset)).length + 1;

void main(List<String> args) {
  if (args.length != 1) throw ArgumentError('Pass the v0.46.0 checkout path');
  final root = Directory(args.single);
  final manifest = jsonDecode(File('docs/routes.json').readAsStringSync());
  require(
    manifest['base'] == '4fd6a503b33ec1888824957bfdbbd71735716024',
    'Unexpected reference revision',
  );
  final routes = manifest['routes'] as List;
  final source = File(root.path + '/' + manifest['source']).readAsStringSync();
  final dart = File('lib/src/destinations.dart').readAsStringSync();
  final declarations = RegExp(
    r'^@Serializable data (object|class) (\w+)Destination(?:\((.*?)\))? : AppDestination$',
    multiLine: true,
    dotAll: true,
  ).allMatches(source).toList();
  final entries = RegExp(
    r'^ +entry<(\w+)Destination> \{',
    multiLine: true,
  ).allMatches(source).toList();
  final roots = RegExp(r'rememberNavBackStack\((\w+)Destination\)')
      .allMatches(source)
      .map((m) => m[1]!)
      .toList();
  final handlers = RegExp(
    r'^\s+(?:[a-z0-9_.]+\.)?([A-Z]\w*Screen|StandaloneTerminal|HomeGitProjectChooser)\(',
    multiLine: true,
  );
  final fields = RegExp(
    r'\s*val (\w+): (String\??|Map<String, String>)(?: = (""|null|emptyMap\(\)))?\s*(?:,|$)',
  );
  final dartClasses = RegExp(
    r'final class (\w+) extends TxDestination \{(.*?)\n\}',
    dotAll: true,
  ).allMatches(dart).toList();
  require(
    declarations.length == 49 &&
        entries.length == 49 &&
        routes.length == 49 &&
        dartClasses.length == 49,
    'Route count drift',
  );
  require(
    roots.join(',') == 'Home,Agent,Workspace,Settings',
    'Root stack drift',
  );
  final ids = <String>{};
  var fieldCount = 0;
  for (var i = 0; i < declarations.length; i++) {
    final decl = declarations[i];
    final label = decl[2]!;
    final route = routes[i];
    final id = label[0].toLowerCase() + label.substring(1);
    require(
      ids.add(id) &&
          route['id'] == id &&
          route['root'] == roots.contains(label) &&
          route['kotlin'] == label + 'Destination' &&
          route['dart'] == label + 'Route' &&
          route['declarationLine'] == lineOf(source, decl.start),
      'Route mismatch: ' + label,
    );
    final entry = entries.singleWhere((e) => e[1] == label);
    final next = entries.indexOf(entry) + 1;
    final block = source.substring(
      entry.start,
      next == entries.length ? source.length : entries[next].start,
    );
    final handler = handlers.firstMatch(block)?[1];
    require(
      route['entryLine'] == lineOf(source, entry.start) &&
          handler != null &&
          handler == route['compose'],
      'Entry mismatch: ' + label,
    );
    final target = route['target'];
    final file = File(root.path + '/' + target['path']);
    final line = file.readAsLinesSync()[(target['line'] as int) - 1];
    require(
      line.contains('fun ' + handler! + '('),
      'Target mismatch: ' + label,
    );
    final classBody = dartClasses[i][2]!;
    require(
      dartClasses[i][1] == route['dart'] &&
          classBody.contains('get id => TxRouteId.' + id + ';'),
      'Dart route mismatch: ' + label,
    );
    final args = route['fields'] as List;
    require((decl[1] == 'object') == args.isEmpty, 'Unexpected type: ' + label);
    var text = (decl[3] ?? '').replaceAll(RegExp(r'//.*'), '');
    var index = 0;
    while (text.trim().isNotEmpty) {
      final match = fields.matchAsPrefix(text);
      require(match != null, 'Unknown Kotlin parameter in ' + label);
      final field = args[index++];
      final name = match![1]!;
      final type = match[2]!;
      final defaultValue = switch (match[3]) {
        'emptyMap()' => 'const <String, String>{}',
        '""' => "''",
        final value => value,
      };
      final dartField = 'final ' + type + ' ' + name + ';';
      final dartArg = switch (defaultValue) {
        null => 'required this.' + name + ',',
        'null' => 'this.' + name + ',',
        "''" => 'this.' + name + " = '',",
        _ => 'Map<String, String> initialVariables = const {},',
      };
      require(
        field['name'] == name &&
            field['type'] == type &&
            field['default'] == defaultValue &&
            classBody.contains(dartField) &&
            RegExp(
              RegExp.escape(dartArg.substring(0, dartArg.length - 1)) +
                  r'(?=,|\})',
            ).hasMatch(classBody),
        'Field mismatch: ' + label + '.' + name,
      );
      text = text.substring(match.end);
      fieldCount++;
    }
    require(
      index == args.length &&
          RegExp(r'^\s*final ', multiLine: true).allMatches(classBody).length ==
              index,
      'Field count mismatch: ' + label,
    );
  }
  require(fieldCount == 14, 'Field count drift');
  stdout.writeln(
    '49 declarations, 49 registered handlers, 49 Dart payloads, '
    '4 root stacks, 14 typed fields and defaults verified.',
  );
}

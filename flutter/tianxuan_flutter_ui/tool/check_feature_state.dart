/// Offline validator for the archived v0.46.0 feature PSI extraction.
/// This does not compile Android, re-run PSI or prove Flutter behavior.
import 'dart:convert';
import 'dart:io';

void require(bool valid, String reason) {
  if (!valid) throw StateError(reason);
}

List<List<String>> rows(String path, String expectedHeader) {
  final lines = File(path).readAsLinesSync();
  require(lines.isNotEmpty && lines.first == expectedHeader, 'Header: ' + path);
  final columns = expectedHeader.split('\t').length;
  return lines.skip(1).map((line) {
    final fields = line.split('\t');
    require(
      fields.length == columns && fields.every((cell) => cell.isNotEmpty),
      'Bad row: ' + path,
    );
    return fields;
  }).toList();
}

Future<List<String>> blobs(Directory root, List<String> paths) async {
  final git = await Process.start('git', [
    'hash-object',
    '--no-filters',
    '--stdin-paths',
  ], workingDirectory: root.path);
  final output = git.stdout
      .transform(utf8.decoder)
      .transform(const LineSplitter())
      .toList();
  final errors = git.stderr.transform(utf8.decoder).join();
  for (final file in paths) {
    git.stdin.writeln(file);
  }
  await git.stdin.close();
  final code = await git.exitCode;
  require(code == 0, 'Cannot hash release files: ' + await errors);
  final result = await output;
  require(result.length == paths.length, 'Incomplete Git output');
  return result;
}

Future<void> main(List<String> args) async {
  if (args.length != 1)
    throw ArgumentError('Specify a v0.46.0 source directory.');
  final root = Directory(Directory(args.single).resolveSymbolicLinksSync());
  const folder = 'docs/feature-state';
  final sources = rows(
    '$folder/sources.tsv',
    'id\tmodule\tpath\tgit_blob\tdecl_count',
  );
  final production =
      Directory(root.path + '/feature')
          .listSync(recursive: true, followLinks: false)
          .whereType<File>()
          .map(
            (file) =>
                file.path.substring(root.path.length + 1).replaceAll('\\', '/'),
          )
          .where(
            (path) => RegExp(r'^feature/[^/]+/src/main/.*\.kt$').hasMatch(path),
          )
          .toList()
        ..sort();
  require(
    sources.length == 252 && production.length == sources.length,
    'Expected 252 production feature Kotlin files.',
  );
  final originalHashes = await blobs(root, production);
  final byId = <String, List<String>>{};
  final modules = <String>{};
  final counts = <String, int>{};
  for (var i = 0; i < sources.length; i++) {
    final row = sources[i];
    final id = row[0];
    final path = production[i];
    require(
      path == row[2] &&
          path.split('/')[1] == row[1] &&
          originalHashes[i] == row[3] &&
          !byId.containsKey(id),
      'Release path or Git blob differs: ' + path,
    );
    byId[id] = row;
    modules.add(row[1]);
    counts[id] = 0;
  }
  require(modules.length == 17, 'Feature module count drift');
  final tables = [
    'sources',
    'unnamed',
    ...modules,
  ].map((m) => '$folder/$m.tsv').toList();
  final hashes = await blobs(Directory.current, tables);
  final locked = rows('$folder/index.lock.tsv', 'table\tgit_blob');
  require(locked.length == tables.length, 'Index lock count drift');
  for (final (i, path) in tables.indexed) {
    require(
      locked[i][0] == path && locked[i][1] == hashes[i],
      'Index drift: ' + path,
    );
  }

  var marked = 0;
  var declared = 0;
  var total = 0;
  final allPositions = <String>{};
  final kinds = <String, int>{};
  for (final module in modules) {
    final symbols = rows(
      '$folder/$module.tsv',
      'file\tline\tcolumn\tkind\towner\tname\tmode\texplicit_type\tbinding\tstate_calls',
    );
    var currentId = '';
    var lines = <String>[];
    for (final row in symbols) {
      final id = row[0];
      final file = byId[id];
      require(file != null && file[1] == module, 'Unknown source ID: ' + id);
      if (currentId != id) {
        currentId = id;
        lines = File(root.path + '/' + file![2]).readAsLinesSync();
      }
      final line = int.parse(row[1]) - 1;
      final column = int.parse(row[2]) - 1;
      final anchor = row.take(3).join(':');
      require(
        line >= 0 &&
            line < lines.length &&
            column >= 0 &&
            lines[line].startsWith(row[5], column) &&
            allPositions.add(anchor),
        'Identifier/coordinate mismatch: ' + anchor,
      );
      counts[id] = counts[id]! + 1;
      kinds.update(row[3], (v) => v + 1, ifAbsent: () => 1);
      if (row[7] != '-') declared++;
      if (row[9] != '-') marked++;
      total++;
    }
  }
  for (final source in sources) {
    require(
      counts[source[0]] == int.parse(source[4]),
      'Missing rows for ' + source[2],
    );
  }
  final unnamed = rows(
    '$folder/unnamed.tsv',
    'file\tline\tcolumn\tkind\towner\tinput_form\texplicit_type\tfirst_code_unit\tlength_utf16',
  );
  final anonymousPositions = <String>{};
  var destructuring = 0;
  var previousId = '';
  var lines = <String>[];
  for (final row in unnamed) {
    final id = row[0];
    require(byId.containsKey(id), 'Unknown unnamed input file: ' + id);
    if (previousId != id) {
      previousId = id;
      lines = File(root.path + '/' + byId[id]![2]).readAsLinesSync();
    }
    final line = int.parse(row[1]) - 1;
    final column = int.parse(row[2]) - 1;
    final anchor = row.take(3).join(':');
    require(
      line >= 0 &&
          line < lines.length &&
          column >= 0 &&
          column < lines[line].length &&
          lines[line].codeUnitAt(column) == int.parse(row[7]) &&
          int.parse(row[8]) > 0 &&
          anonymousPositions.add(anchor),
      'Unnamed parameter mismatch: ' + anchor,
    );
    if (row[5] == 'destructuring') destructuring++;
  }
  require(
    total == 11932 &&
        declared == 5465 &&
        marked == 1687 &&
        unnamed.length == 564 &&
        destructuring == 48,
    'Unexpected PSI baseline totals',
  );
  stdout.writeln(
    'Verified 17 modules, 252 Git blobs, $total uniquely anchored '
    'named declarations ($declared explicit types, $marked with state-call markers).',
  );
  stdout.writeln(kinds);
  stdout.writeln(
    'Verified 516 anonymous function-type slots and 48 destructuring wrappers.',
  );
}

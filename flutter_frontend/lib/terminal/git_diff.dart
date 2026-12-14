/// Only @@ hunks grant line numbers. Inside a hunk, +++ or --- may be content.
enum GitLineKind { header, context, addition, removal }

class GitLine {
  const GitLine(this.text, this.kind, {this.before, this.after});
  final String text;
  final GitLineKind kind;
  final int? before;
  final int? after;
}

final _hunk = RegExp(r'^@@ -(\d+)(?:,(\d+))? \+(\d+)(?:,(\d+))? @@');

List<GitLine> parseGitPreview(String preview) {
  const mark = '\ndiff：\n';
  final divider = preview.indexOf(mark);
  final patch = divider < 0
      ? preview
      : preview.substring(divider + mark.length);
  final lines = patch.split('\n');
  if (lines.isNotEmpty && lines.last.isEmpty) lines.removeLast();

  var before = 0, after = 0, oldLeft = 0, newLeft = 0;
  final output = <GitLine>[];
  for (final line in lines) {
    final hunk = _hunk.firstMatch(line);
    if (hunk != null) {
      before = int.tryParse(hunk[1]!) ?? 0;
      after = int.tryParse(hunk[3]!) ?? 0;
      oldLeft = int.tryParse(hunk[2] ?? '1') ?? 0;
      newLeft = int.tryParse(hunk[4] ?? '1') ?? 0;
    } else if (line.startsWith('-') && oldLeft > 0) {
      output.add(
        GitLine(line.substring(1), GitLineKind.removal, before: before++),
      );
      oldLeft--;
      continue;
    } else if (line.startsWith('+') && newLeft > 0) {
      output.add(
        GitLine(line.substring(1), GitLineKind.addition, after: after++),
      );
      newLeft--;
      continue;
    } else if (line.startsWith(' ') && oldLeft > 0 && newLeft > 0) {
      output.add(
        GitLine(
          line.substring(1),
          GitLineKind.context,
          before: before++,
          after: after++,
        ),
      );
      oldLeft--;
      newLeft--;
      continue;
    } else if (!line.startsWith(r'\ No newline')) {
      // A truncated hunk must not consume metadata from the next file.
      oldLeft = newLeft = 0;
    }
    output.add(GitLine(line, GitLineKind.header));
  }
  return output;
}

typedef GitPair = ({GitLine? before, GitLine? after, GitLine? header});

List<GitPair> splitGitPreview(List<GitLine> lines) {
  final rows = <GitPair>[];
  final removed = <GitLine>[], added = <GitLine>[];
  void flush() {
    for (var i = 0; i < removed.length || i < added.length; i++) {
      rows.add((
        before: i < removed.length ? removed[i] : null,
        after: i < added.length ? added[i] : null,
        header: null,
      ));
    }
    removed.clear();
    added.clear();
  }

  for (final line in lines) {
    switch (line.kind) {
      case GitLineKind.header:
        flush();
        rows.add((before: null, after: null, header: line));
      case GitLineKind.context:
        flush();
        rows.add((before: line, after: line, header: null));
      case GitLineKind.removal:
        if (added.isNotEmpty) flush();
        removed.add(line);
      case GitLineKind.addition:
        added.add(line);
    }
  }
  flush();
  return rows;
}

// Only two built-in examples. No text, filesystem paths or session IDs cross FFI.
import 'dart:ffi';
import 'dart:io' show Platform;

enum ChatSample {
  parallel(3, '示例 A · 并行检查', [
    0x53034120,
    0x53111000,
    0x53223100,
    0x53334650,
    0x53443200,
  ]),
  verify(7, '示例 B · 待核验', [0x57032000, 0x57111000, 0x57223530]);

  const ChatSample(this.id, this.title, this._expected);
  final int id;
  final String title;

  // Integrity guards for this closed v1 ABI, never a source of display data.
  final List<int> _expected;

  bool matches(String query) =>
      title.toLowerCase().contains(query.trim().toLowerCase());
}

enum SampleRole { user, tool, subagent }

enum SamplePhase { running, waiting, unknown, success }

typedef SampleRow = ({
  int source,
  SampleRole role,
  SamplePhase? phase,
  int? result,
});

typedef SampleView = ({
  ChatSample sample,
  int? prompt,
  int? latest,
  List<SampleRow> rows,
});

typedef SampleCall = int Function(int sample, int slot);

enum SampleIssue {
  unavailable('无法加载 Android 预览库。'),
  incompatible('原生接口版本不匹配。'),
  missing('当前预览库没有合成会话入口。'),
  rejected('预览库拒绝了该示例。'),
  failed('无法读取完整示例，请返回列表。'),
  unexpected('示例数据不一致，未展示任何消息。');

  const SampleIssue(this.message);
  final String message;
}

/// A complete immutable display frame, or one bounded diagnostic.
final class SampleReport {
  const SampleReport._ok(SampleView value) : view = value, issue = null;
  const SampleReport._blocked(SampleIssue reason) : issue = reason, view = null;

  final SampleView? view;
  final SampleIssue? issue;

  static SampleReport android(ChatSample sample) {
    if (!Platform.isAndroid) {
      return const SampleReport._blocked(SampleIssue.unavailable);
    }
    try {
      return fromLibrary(
        DynamicLibrary.open('libtianxuan_android_bridge.so'),
        sample,
      );
    } on Object {
      return const SampleReport._blocked(SampleIssue.unavailable);
    }
  }

  static SampleReport fromLibrary(DynamicLibrary library, ChatSample sample) {
    const symbol = 'tianxuan_builtin_chat_item_v1';
    return check(
      sample,
      version: () => library.lookupFunction<Uint32 Function(), int Function()>(
        'tianxuan_bridge_abi_version',
      )(),
      lookup: () => library.providesSymbol(symbol)
          ? library.lookupFunction<Int32 Function(Uint32, Uint32), SampleCall>(
              symbol,
            )
          : null,
    );
  }

  /// The caller cannot supply a numeric ID, slot, count or buffer. The native
  /// header never controls the read bound. Fail closed on the first mismatch.
  static SampleReport check(
    ChatSample sample, {
    required int Function() version,
    required SampleCall? Function() lookup,
  }) {
    try {
      if (version() != 1) {
        return const SampleReport._blocked(SampleIssue.incompatible);
      }
    } on Object {
      return const SampleReport._blocked(SampleIssue.incompatible);
    }
    final SampleCall? call;
    try {
      call = lookup();
    } on Object {
      return const SampleReport._blocked(SampleIssue.missing);
    }
    if (call == null) return const SampleReport._blocked(SampleIssue.missing);

    final frame = <int>[];
    try {
      for (var slot = 0; slot < sample._expected.length; slot++) {
        final word = call(sample.id, slot);
        // Check the full word, not just the decoded fields: tag, sample,
        // slot, order, source/result positions and reserved bits all matter.
        if (word != sample._expected[slot]) {
          return SampleReport._blocked(switch (word) {
            -1 => SampleIssue.rejected,
            -2 => SampleIssue.failed,
            _ => SampleIssue.unexpected,
          });
        }
        frame.add(word);
      }
    } on Object {
      return const SampleReport._blocked(SampleIssue.failed);
    }

    // The wire uses 0 for absent, otherwise one-based source positions.
    // Expose indices into the original synthetic input, not the flattened list.
    int? position(int nibble) => nibble == 0 ? null : nibble - 1;
    final rows = <SampleRow>[];
    for (final word in frame.skip(1)) {
      final role = switch ((word >> 12) & 15) {
        1 => SampleRole.user,
        3 => SampleRole.tool,
        4 => SampleRole.subagent,
        _ => null,
      };
      if (role == null) {
        return const SampleReport._blocked(SampleIssue.unexpected);
      }
      final SamplePhase? phase;
      switch ((word >> 8) & 15) {
        case 0:
          phase = null;
        case 1:
          phase = SamplePhase.running;
        case 2:
          phase = SamplePhase.waiting;
        case 5:
          phase = SamplePhase.unknown;
        case 6:
          phase = SamplePhase.success;
        default:
          return const SampleReport._blocked(SampleIssue.unexpected);
      }
      rows.add((
        source: ((word >> 16) & 15) - 1,
        role: role,
        phase: phase,
        result: position((word >> 4) & 15),
      ));
    }
    return SampleReport._ok((
      sample: sample,
      prompt: position((frame.first >> 8) & 15),
      latest: position((frame.first >> 4) & 15),
      rows: List<SampleRow>.unmodifiable(rows),
    ));
  }
}

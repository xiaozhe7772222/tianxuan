// Optional local estimate. No transcript, project, model or tool crosses FFI.
import 'dart:ffi';
import 'dart:io' show Platform;

enum BudgetReserve {
  chat(0),
  protocol(1);

  const BudgetReserve(this.code);
  final int code;
}

typedef BudgetInput = ({int window, int ratio, BudgetReserve reserve});
typedef BudgetCall = int Function(int window, int ratio, int reserve);

enum BudgetIssue {
  invalid('请输入范围内的十进制整数，不要添加符号、空格或前导零。'),
  unavailable('无法加载 Android 预览库。'),
  incompatible('原生接口版本不匹配。'),
  missing('当前预览库没有本地预算入口。'),
  rejected('原生接口拒绝了这组设置。'),
  failed('本次预检失败，请手动重试。'),
  unexpected('原生结果不符合预算接口约定。');

  const BudgetIssue(this.message);
  final String message;
}

/// A signed token estimate or a diagnostic, never a send decision.
final class SessionBudget {
  const SessionBudget._ok(int value) : allowance = value, issue = null;
  const SessionBudget._blocked(BudgetIssue reason)
    : issue = reason,
      allowance = null;

  final int? allowance;
  final BudgetIssue? issue;

  static bool _valid(BudgetInput input) =>
      input.window >= 4000 &&
      input.window <= 2000000 &&
      input.ratio >= 10 &&
      input.ratio <= 100;

  // Do not turn a pasted sign, exponent, separator or suffix into another
  // valid integer. Check length before parsing, without clipping the input.
  static int? _decimal(String text, int maxDigits) {
    if (text.isEmpty ||
        text.length > maxDigits ||
        text.startsWith('0') ||
        text.codeUnits.any((c) => c < 48 || c > 57)) {
      return null;
    }
    return int.tryParse(text, radix: 10);
  }

  static BudgetInput? parse(
    String window,
    String ratio,
    BudgetReserve reserve,
  ) {
    final w = _decimal(window, 7);
    final r = _decimal(ratio, 3);
    if (w == null || r == null) return null;
    final value = (window: w, ratio: r, reserve: reserve);
    return _valid(value) ? value : null;
  }

  /// Open only after a valid, explicit tap, never when rendering the pane.
  static SessionBudget android(BudgetInput input) {
    if (!_valid(input)) {
      return const SessionBudget._blocked(BudgetIssue.invalid);
    }
    if (!Platform.isAndroid) {
      return const SessionBudget._blocked(BudgetIssue.unavailable);
    }
    try {
      return fromLibrary(
        DynamicLibrary.open('libtianxuan_android_bridge.so'),
        input,
      );
    } on Object {
      return const SessionBudget._blocked(BudgetIssue.unavailable);
    }
  }

  static SessionBudget fromLibrary(DynamicLibrary library, BudgetInput input) {
    const symbol = 'tianxuan_session_history_limit_v1';
    return check(
      input,
      version: () => library.lookupFunction<Uint32 Function(), int Function()>(
        'tianxuan_bridge_abi_version',
      )(),
      lookup: () => library.providesSymbol(symbol)
          ? library.lookupFunction<
              Int32 Function(Uint32, Uint32, Uint32),
              BudgetCall
            >(symbol)
          : null,
    );
  }

  /// Older version-1 libraries may not have this optional symbol. Validate
  /// before any Uint32 narrowing: e.g. 2^32 + 4000 must not alias 4000.
  static SessionBudget check(
    BudgetInput input, {
    required int Function() version,
    required BudgetCall? Function() lookup,
  }) {
    if (!_valid(input)) {
      return const SessionBudget._blocked(BudgetIssue.invalid);
    }
    try {
      if (version() != 1) {
        return const SessionBudget._blocked(BudgetIssue.incompatible);
      }
    } on Object {
      return const SessionBudget._blocked(BudgetIssue.incompatible);
    }
    final BudgetCall? call;
    try {
      call = lookup();
    } on Object {
      return const SessionBudget._blocked(BudgetIssue.missing);
    }
    if (call == null) return const SessionBudget._blocked(BudgetIssue.missing);
    try {
      // -1/-2 on the wire are failures. Encoded estimates of -1/-2 are not.
      final wire = call(input.window, input.ratio, input.reserve.code);
      return switch (wire) {
        -1 => const SessionBudget._blocked(BudgetIssue.rejected),
        -2 => const SessionBudget._blocked(BudgetIssue.failed),
        >= 16762724 && <= 18769024 => SessionBudget._ok(wire - 16777216),
        _ => const SessionBudget._blocked(BudgetIssue.unexpected),
      };
    } on Object {
      return const SessionBudget._blocked(BudgetIssue.failed);
    }
  }
}

// Independent of TaskPolicyBridge. No discovery, file input or permission.
import 'dart:ffi';
import 'dart:io' show Platform;

enum WorkspaceSample {
  threeRows(1, 101, '三条记录的排序和七个字段'),
  empty(2, 102, '重读成功，列表为空'),
  failedRead(3, 103, '重读失败时不展示结果'),
  falseEmpty(4, 104, '拒绝把重读失败当作空列表'),
  partial(5, 105, '第三次登记失败时不展示部分列表');

  const WorkspaceSample(this.id, this.expected, this.label);
  final int id;
  final int expected;
  final String label;
}

enum SampleOutcome {
  passed('符合预期'),
  unknown('编号无效'),
  failed('回放未通过'),
  mismatch('结果不符'),
  interrupted('调用失败'),
  skipped('未运行');

  const SampleOutcome(this.label);
  final String label;
}

enum SelftestBlock {
  unavailable('未运行：无法加载当前 Android 预览库。'),
  incompatible('未运行：原生接口版本不匹配。'),
  missing('未运行：当前预览库没有自检入口。');

  const SelftestBlock(this.message);
  final String message;
}

typedef WorkspaceSampleCall = int Function(int);

/// A single immutable report. No string or ID from the UI enters FFI.
final class WorkspaceSelftest {
  const WorkspaceSelftest._blocked(this.block) : _outcomes = const {};
  WorkspaceSelftest._completed(Map<WorkspaceSample, SampleOutcome> results)
    : block = null,
      _outcomes = Map.unmodifiable(results);

  final SelftestBlock? block;
  final Map<WorkspaceSample, SampleOutcome> _outcomes;

  SampleOutcome outcome(WorkspaceSample sample) =>
      _outcomes[sample] ?? SampleOutcome.skipped;

  int get passed =>
      _outcomes.values.where((v) => v == SampleOutcome.passed).length;

  /// Called only by the built-in synthetic self-test button.
  static WorkspaceSelftest android() {
    if (!Platform.isAndroid) {
      return const WorkspaceSelftest._blocked(SelftestBlock.unavailable);
    }
    try {
      return fromLibrary(DynamicLibrary.open('libtianxuan_android_bridge.so'));
    } on Object {
      return const WorkspaceSelftest._blocked(SelftestBlock.unavailable);
    }
  }

  /// Separate lookup: the version-1 task ABI may lack this optional symbol.
  static WorkspaceSelftest fromLibrary(DynamicLibrary library) {
    const symbol = 'tianxuan_builtin_workspace_selftest_v1';
    return check(
      version: () => library.lookupFunction<Uint32 Function(), int Function()>(
        'tianxuan_bridge_abi_version',
      )(),
      lookup: () => library.providesSymbol(symbol)
          ? library.lookupFunction<Int32 Function(Uint32), int Function(int)>(
              symbol,
            )
          : null,
    );
  }

  /// Resolve the optional scalar only after confirming the original ABI.
  /// Keep each failure local to its row; never expose native error text.
  static WorkspaceSelftest check({
    required int Function() version,
    required WorkspaceSampleCall? Function() lookup,
  }) {
    try {
      if (version() != 1) {
        return const WorkspaceSelftest._blocked(SelftestBlock.incompatible);
      }
    } on Object {
      return const WorkspaceSelftest._blocked(SelftestBlock.incompatible);
    }
    final WorkspaceSampleCall? run;
    try {
      run = lookup();
    } on Object {
      return const WorkspaceSelftest._blocked(SelftestBlock.missing);
    }
    if (run == null) {
      return const WorkspaceSelftest._blocked(SelftestBlock.missing);
    }

    final rows = <WorkspaceSample, SampleOutcome>{};
    for (final sample in WorkspaceSample.values) {
      try {
        final actual = run(sample.id);
        rows[sample] = switch (actual) {
          -1 => SampleOutcome.unknown,
          -2 => SampleOutcome.failed,
          _ when actual == sample.expected => SampleOutcome.passed,
          _ => SampleOutcome.mismatch,
        };
      } on Object {
        rows[sample] = SampleOutcome.interrupted;
      }
    }
    return WorkspaceSelftest._completed(rows);
  }
}

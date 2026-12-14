import 'dart:ffi';
import 'dart:io';

/// Versioned boundary for the migrated task-transition policy.
final class TaskPolicyBridge {
  TaskPolicyBridge(DynamicLibrary library)
    : _version = library.lookupFunction<Uint32 Function(), int Function()>(
        'tianxuan_bridge_abi_version',
      ),
      _transition = library
          .lookupFunction<
            Int32 Function(Uint32, Uint32),
            int Function(int, int)
          >('tianxuan_task_transition');

  final int Function() _version;
  final int Function(int, int) _transition;

  factory TaskPolicyBridge.open() {
    if (!Platform.isAndroid) {
      throw UnsupportedError('The packaged policy library is Android-only.');
    }
    final bridge = TaskPolicyBridge(
      DynamicLibrary.open('libtianxuan_android_bridge.so'),
    );
    if (bridge._version() != 1) throw StateError('Unsupported policy ABI.');
    return bridge;
  }

  bool allows(int from, int to) => switch (_transition(from, to)) {
    1 => true,
    0 => false,
    _ => throw ArgumentError('Unknown task status code.'),
  };
}

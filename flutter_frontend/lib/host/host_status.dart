import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../visual/asterism_map.dart';

const _host = MethodChannel('top.wkbin.tianxuan.front/host');
Future<void> openNativeWorkbench() =>
    _host.invokeMethod<void>('openNativeWorkbench');

class TianXuanHostStatus extends StatefulWidget {
  const TianXuanHostStatus({super.key, this.workspaceName});
  final String? workspaceName;
  @override
  State<TianXuanHostStatus> createState() => _TianXuanHostStatusState();
}

class _TianXuanHostStatusState extends State<TianXuanHostStatus> {
  late Future<_HostStatus> _status = _readStatus();

  @override
  Widget build(BuildContext context) => FutureBuilder<_HostStatus>(
    future: _status,
    builder: (context, snapshot) {
      final data = snapshot.data;
      final workspace = widget.workspaceName;
      final memory = data == null
          ? null
          : '${(data.availableMemoryBytes / (1024 * 1024)).round()} MiB';
      return AsterismMap(
        readings: {
          if (workspace != null) 1: AsterismReading(workspace),
          if (data != null && memory != null)
            26: AsterismReading(
              memory,
              status: data.lowMemory
                  ? AsterismStatus.attention
                  : AsterismStatus.observed,
            ),
        },
        bottom: Column(
          children: [
            Row(
              children: [
                const Expanded(child: Text('Android 宿主观测')),
                IconButton(
                  tooltip: '刷新宿主状态',
                  onPressed: () => setState(() => _status = _readStatus()),
                  icon: const Icon(Icons.refresh),
                ),
              ],
            ),
            if (snapshot.connectionState != ConnectionState.done)
              const LinearProgressIndicator()
            else if (snapshot.hasError)
              const Text('宿主状态不可用')
            else if (data != null) ...[
              ListTile(
                title: const Text('Android 系统可用内存'),
                subtitle: Text(memory!),
                trailing: Text(data.lowMemory ? '内存紧张' : '未报低内存'),
              ),
              ListTile(
                title: const Text('当前安装包'),
                subtitle: Text(data.packageId),
              ),
            ],
          ],
        ),
      );
    },
  );
}

Future<_HostStatus> _readStatus() async {
  final raw = await _host.invokeMethod<Map<Object?, Object?>>('status');
  return switch (raw) {
    {
      'packageId': final String packageId,
      'availableMemoryBytes': final int bytes,
      'lowMemory': final bool lowMemory,
    } =>
      (packageId: packageId, availableMemoryBytes: bytes, lowMemory: lowMemory),
    _ => throw const FormatException('Invalid TianXuan host status'),
  };
}

typedef _HostStatus = ({
  String packageId,
  int availableMemoryBytes,
  bool lowMemory,
});

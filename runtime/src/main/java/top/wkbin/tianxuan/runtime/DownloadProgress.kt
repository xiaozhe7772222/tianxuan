package top.wkbin.tianxuan.runtime

import top.wkbin.tianxuan.core.model.DistributionTransfer
import top.wkbin.tianxuan.core.model.RuntimeState
import top.wkbin.tianxuan.core.model.TransferPhase

data class DownloadProgress(
    val downloadedBytes: Long,
    val totalBytes: Long?,
    val phase: TransferPhase = TransferPhase.DOWNLOADING,
) {
    private fun transfer(name: String) = DistributionTransfer(name, phase, downloadedBytes, totalBytes)

    val fraction: Float? get() = transfer("").fraction

    fun sizeLabel(): String {
        val received = readableSize(downloadedBytes.coerceAtLeast(0))
        return transfer("").knownTotal?.let { "$received / ${readableSize(it)}" } ?: received
    }

    internal fun initialization(name: String, base: Float, span: Float): RuntimeState.Initializing {
        val transfer = transfer(name)
        val weight = if (phase == TransferPhase.EXTRACTING) 1f else transfer.fraction ?: 0f
        return RuntimeState.Initializing(
            step = when (phase) {
                TransferPhase.CONNECTING -> "连接镜像源 $name"
                TransferPhase.DOWNLOADING -> "下载 $name"
                TransferPhase.EXTRACTING -> "解压 $name"
            },
            progress = (base + weight * span).coerceIn(0f, 1f),
            detail = if (phase == TransferPhase.DOWNLOADING) sizeLabel() else null,
            transfer = transfer,
        )
    }

    companion object {
        internal fun connecting() = DownloadProgress(0, null, TransferPhase.CONNECTING)
        internal fun extracting() = DownloadProgress(0, null, TransferPhase.EXTRACTING)

        private fun readableSize(bytes: Long): String {
            if (bytes < 1024) return "$bytes B"
            val size = if (bytes < 1048576) 1024L else 1048576L
            val unit = if (size == 1024L) "KiB" else "MiB"
            val tenth = bytes % size * 10 / size
            return "${bytes / size}.$tenth $unit"
        }
    }
}

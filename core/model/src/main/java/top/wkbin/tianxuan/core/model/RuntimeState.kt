package top.wkbin.tianxuan.core.model

sealed interface RuntimeState {
    data object NotInitialized : RuntimeState

    data class Initializing(
        val step: String,
        val progress: Float,
        val detail: String? = null,
        // progress is a weighted setup estimate. Only a measured transfer has a byte fraction.
        val transfer: DistributionTransfer? = null,
    ) : RuntimeState

    data object Ready : RuntimeState

    data class Error(
        val throwable: Throwable,
    ) : RuntimeState
}

enum class TransferPhase { CONNECTING, DOWNLOADING, EXTRACTING }

data class DistributionTransfer(
    val distribution: String,
    val phase: TransferPhase,
    val downloadedBytes: Long,
    val totalBytes: Long?,
) {
    val knownTotal: Long?
        get() = totalBytes?.takeIf {
            phase == TransferPhase.DOWNLOADING && it > 0 && downloadedBytes in 0..it
        }

    val fraction: Float?
        get() = knownTotal?.let { total ->
            // A Float can round the penultimate byte to 1 for a large image.
            if (downloadedBytes == total) 1f else (downloadedBytes.toDouble() / total).toFloat().coerceAtMost(0.99999994f)
        }

    val percent: Int?
        get() = knownTotal?.let { total ->
            if (downloadedBytes == total) 100 else (downloadedBytes * 100.0 / total).toInt().coerceAtMost(99)
        }
}

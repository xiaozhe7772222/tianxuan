package top.wkbin.tianxuan.runtime.rootfs

import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import top.wkbin.tianxuan.runtime.DownloadProgress

/** Each registry attempt gets its own counters. Serialize updates and emission from all three workers. */
internal class LayerTransfer(
    sizes: List<Long?>,
    private val emit: suspend (DownloadProgress) -> Unit,
) {
    private val mutex = Mutex()
    private val bytes = LongArray(sizes.size)
    private val total = sizes.checkedTotal()
    private var received = 0L

    suspend fun report(index: Int, current: Long) {
        mutex.withLock {
            if (current < 0L || current == bytes[index]) return
            received += current - bytes[index]
            bytes[index] = current
            emit(DownloadProgress(received, total))
        }
    }

    // A partial manifest is not the size of the download. Never invent 100% from it.
    private fun List<Long?>.checkedTotal(): Long? {
        var sum = 0L
        for (size in this) {
            if (size == null || size <= 0L || size > Long.MAX_VALUE - sum) return null
            sum += size
        }
        return sum.takeIf { it > 0 }
    }
}

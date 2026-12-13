package top.wkbin.tianxuan.runtime.rootfs

import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive

/** Cancellation is never a reason to reset staging or contact the next mirror. */
internal suspend fun Throwable.retryableMirrorFailure(): Throwable {
    if (this is CancellationException) throw this
    currentCoroutineContext().ensureActive() // Cancellation can race a network exception.
    return this
}

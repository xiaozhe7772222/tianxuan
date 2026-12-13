package top.wkbin.tianxuan.runtime.rootfs

import java.io.IOException
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Job
import kotlinx.coroutines.cancel
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertFalse
import org.junit.Assert.assertSame
import org.junit.Test

class MirrorFailureTest {
    @Test fun explicitCancellationDoesNotReachAnotherMirror() = runBlocking {
        val cancelled = CancellationException("cancel")
        val result = runCatching { cancelled.retryableMirrorFailure() }
        assertSame(cancelled, result.exceptionOrNull())
    }

    @Test fun cancelledScopeDoesNotRetryAFailedRead() = runBlocking {
        var retried = false
        try {
            coroutineScope {
                coroutineContext[Job]!!.cancel()
                IOException("interrupted").retryableMirrorFailure()
                retried = true
            }
        } catch (_: CancellationException) {
            // The inner scope is expected to exit with cancellation.
        }
        assertFalse(retried)
    }

    @Test fun genuineTransportFailureStillReachesExistingFallback() = runBlocking {
        val error = IOException("read failed")
        assertSame(error, error.retryableMirrorFailure())
    }
}

package top.wkbin.tianxuan.ui.settings

import java.io.IOException
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import top.wkbin.tianxuan.core.tools.ModelConnectionHttpFailure
import top.wkbin.tianxuan.feature.settings.R

class ModelConnectionNoticeTest {
    @Test fun retainsHttpStatusWithoutLoggingInputsOrServerText() = runBlocking {
        val messages = mapOf(
            401 to R.string.settings_connection_auth,
            402 to R.string.settings_connection_billing,
            403 to R.string.settings_connection_access,
            404 to R.string.settings_connection_endpoint,
            429 to R.string.settings_connection_limit,
            503 to R.string.settings_connection_server,
            422 to R.string.settings_connection_http,
        )
        for ((code, message) in messages) {
            val log = mutableListOf<String>()
            val result = ModelConnectionNotice.probe({ log += it }) { throw ModelConnectionHttpFailure(code) }
            assertFalse(result.success)
            assertEquals(message, result.messageId)
            assertEquals(code, result.status)
            assertEquals(listOf("Connection test failed: HTTP $code"), log)
        }
    }

    @Test fun transportTextIsNotLoggedOrInterpretedAsAnHttpCode() = runBlocking {
        val log = mutableListOf<String>()
        val result = ModelConnectionNotice.probe({ log += it }) { throw IOException("HTTP 401 / fixture-only") }
        assertFalse(result.success)
        assertEquals(null, result.status)
        assertEquals(R.string.settings_connection_generic, result.messageId)
        assertEquals(listOf("Connection test failed"), log)
    }

    @Test fun cancellationAndSuccessAreNotWarnings() = runBlocking {
        val log = mutableListOf<String>()
        val cancelled = runCatching {
            ModelConnectionNotice.probe({ log += it }) { throw CancellationException() }
        }.exceptionOrNull()
        assertTrue(cancelled is CancellationException)
        assertTrue(ModelConnectionNotice.probe({ log += it }) {}.success)
        assertTrue(log.isEmpty())
    }
}

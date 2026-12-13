package top.wkbin.tianxuan.core.tools

import kotlinx.coroutines.runBlocking
import okhttp3.OkHttpClient
import okhttp3.mockwebserver.MockResponse
import okhttp3.mockwebserver.MockWebServer
import org.junit.Assert.assertTrue
import org.junit.Test

/** Exercises the connection tester without requiring a real provider, API key, or model. */
class ModelConnectionBoundaryTest {
    private val limit = 2 * 1024 * 1024

    @Test fun exactLimitIsAcceptedWithAndWithoutLength() = runBlocking {
        MockWebServer().use { server ->
            server.start()
            val tester = AgentModelConnectionTester(OkHttpClient())
            val text = "x".repeat(limit)
            server.enqueue(MockResponse().setBody(text))
            server.enqueue(MockResponse().setChunkedBody(text, 8192))
            repeat(2) { tester.test(server.url("/v1").toString(), "", null) }
            assertTrue(server.requestCount == 2)
        }
    }

    @Test fun declaredAndChunkedOversizedSuccessAreBothRejected() = runBlocking {
        MockWebServer().use { server ->
            server.start()
            val tester = AgentModelConnectionTester(OkHttpClient())
            val text = "x".repeat(limit + 1)
            server.enqueue(MockResponse().setBody(text))
            server.enqueue(MockResponse().setChunkedBody(text, 8192))
            repeat(2) {
                val error = runCatching { tester.test(server.url("/v1").toString(), "", null) }.exceptionOrNull()
                assertTrue(error is IllegalStateException)
            }
            assertTrue(server.requestCount == 2)
        }
    }

    @Test fun largeFailureKeepsActualStatusNotAResponseBodyOrSizeError() = runBlocking {
        MockWebServer().use { server ->
            server.start()
            val tester = AgentModelConnectionTester(OkHttpClient())
            val errorBody = "HTTP 418 " + "x".repeat(limit)
            server.enqueue(MockResponse().setResponseCode(401).setBody(errorBody))
            val error = runCatching { tester.test(server.url("/v1").toString(), "", null) }.exceptionOrNull()
            assertTrue(error is IllegalStateException && error.message == "HTTP 401")
            assertTrue(server.requestCount == 1)
        }
    }
}

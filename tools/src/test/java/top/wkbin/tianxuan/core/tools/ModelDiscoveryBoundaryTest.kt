package top.wkbin.tianxuan.core.tools

import java.io.IOException
import java.net.InetAddress
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.runBlocking
import okhttp3.OkHttpClient
import okhttp3.mockwebserver.MockResponse
import okhttp3.mockwebserver.MockWebServer
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

/** All input is synthetic. Never print the response or the exception under test. */
class ModelDiscoveryBoundaryTest {
    private val server = MockWebServer()
    private val client = AgentModelDiscovery(OkHttpClient())
    private val provider = AgentProviderDefinition(
        id = "custom",
        name = "Custom",
        baseUrl = "",
        group = ProviderGroup.CUSTOM,
        apiKeyOptional = true,
    )
    private val marker = "LIST_TEST_ECHO"
    private val maxBytes = 4 * 1024 * 1024

    @Before fun start() = server.start(InetAddress.getLoopbackAddress(), 0)
    @After fun stop() = server.shutdown()

    private suspend fun fetch(discovery: AgentModelDiscovery = client) =
        discovery.discover(provider, server.url("/v1").toString(), null)

    private suspend fun failure(response: MockResponse): ModelDiscoveryResponseException {
        server.enqueue(response)
        return safeFailure(runCatching { fetch() }.exceptionOrNull())
    }

    private fun safeFailure(error: Throwable?): ModelDiscoveryResponseException {
        assertTrue(error is ModelDiscoveryResponseException)
        error as ModelDiscoveryResponseException
        assertFalse(error.message.orEmpty().contains(marker))
        assertFalse(error.stackTraceToString().contains(marker))
        assertTrue(error.suppressed.isEmpty())
        // Coroutine stack recovery can wrap one sanitized exception in an identical copy.
        // Accept only that shape, never an underlying HTTP, transport or parser failure.
        error.cause?.let { original ->
            assertTrue(original is ModelDiscoveryResponseException && original !== error)
            assertTrue(original.message == error.message)
            assertTrue(original.cause == null && original.suppressed.isEmpty())
            assertFalse(original.stackTraceToString().contains(marker))
        }
        return error
    }

    @Test fun keepsOnlyTheActualHttpStatusAndAllowsAnotherRefresh() = runBlocking {
        val codes = listOf(401, 402, 403, 404, 429, 503)
        for (code in codes) {
            val error = failure(MockResponse().setResponseCode(code).setBody("HTTP 418 $marker"))
            assertTrue(error.message == "获取模型失败 HTTP $code")
        }
        server.enqueue(MockResponse().setBody("""{"data":[{"id":"chat"}]}"""))
        assertEquals(listOf("chat"), fetch())
        assertEquals(codes.size + 1, server.requestCount)
    }

    @Test fun oversizedFailureStillReportsTheActualHttpStatus() = runBlocking {
        val response = MockResponse().setResponseCode(401).setBody(marker + " ".repeat(maxBytes))
        assertTrue(failure(response).message == "获取模型失败 HTTP 401")
    }

    @Test fun htmlErrorDoesNotIncludeResponseHeadersOrPageText() = runBlocking {
        val error = failure(
            MockResponse()
                .setHeader("Content-Type", "text/html; note=$marker")
                .setBody("<html>$marker</html>"),
        )
        assertTrue(error.message == "模型接口返回了网页而不是 JSON（HTTP 200）")
    }

    @Test fun parseErrorDoesNotRetainTheInputOrCause() = runBlocking {
        val error = failure(MockResponse().setBody("""{"data": [ "$marker" """))
        assertTrue(error.message == "模型接口返回的 JSON 无法解析")
    }

    @Test fun invalidStructureAndNonObjectHaveControlledErrors() = runBlocking {
        val shape = failure(MockResponse().setBody("""{"models":{"name":"$marker"}}"""))
        assertTrue(shape.message == "模型接口返回的 JSON 结构不符合预期")
        val topLevel = failure(MockResponse().setBody("""["$marker"]"""))
        assertTrue(topLevel.message == "模型接口返回的 JSON 顶层不是对象")
    }

    @Test fun exactLimitRemainsValidForFixedAndChunkedLists() = runBlocking {
        val valid = """{"data":[{"id":"chat"}]}""".padEnd(maxBytes)
        server.enqueue(MockResponse().setBody(valid))
        server.enqueue(MockResponse().setChunkedBody(valid, 8192))
        repeat(2) { assertEquals(listOf("chat"), fetch()) }
    }

    @Test fun validPrefixCannotHideOneExtraByte() = runBlocking {
        val oversize = """{"data":[{"id":"chat"}]}""".padEnd(maxBytes + 1)
        val fixed = failure(MockResponse().setBody(oversize))
        assertTrue(fixed.message == "模型接口响应过大")
        val chunked = failure(MockResponse().setChunkedBody(oversize, 8192))
        assertTrue(chunked.message == "模型接口响应过大")
    }

    @Test fun alternateSchemaStillSortsFiltersAndDeduplicates() = runBlocking {
        val data = """{"models":[{"name":"b"},{"model":"a"},{"name":"a"},{"name":"embedding"}]}"""
        server.enqueue(MockResponse().setBody(data))
        assertEquals(listOf("a", "b"), fetch())
        assertEquals(1, server.requestCount)
    }

    @Test fun transportDiagnosticCannotEscapeViaTheThrowable() = runBlocking {
        val failing = OkHttpClient.Builder().addInterceptor { throw IOException(marker) }.build()
        val error = runCatching { fetch(AgentModelDiscovery(failing)) }.exceptionOrNull()
        assertTrue(safeFailure(error).message == "获取模型列表失败，请检查接口地址、密钥和网络")
        assertEquals(0, server.requestCount)
    }

    @Test fun cancellationIsNotTreatedAsAProviderFailure() = runBlocking {
        val cancelled = OkHttpClient.Builder().addInterceptor { throw CancellationException() }.build()
        val error = runCatching { fetch(AgentModelDiscovery(cancelled)) }.exceptionOrNull()
        assertTrue(error is CancellationException)
        assertEquals(0, server.requestCount)
    }
}

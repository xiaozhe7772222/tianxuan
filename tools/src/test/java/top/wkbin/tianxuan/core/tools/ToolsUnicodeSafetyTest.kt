package top.wkbin.tianxuan.core.tools

import kotlinx.coroutines.runBlocking
import okhttp3.OkHttpClient
import okhttp3.mockwebserver.MockResponse
import okhttp3.mockwebserver.MockWebServer
import org.junit.After
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

class ToolsUnicodeSafetyTest {
    private val rocket = "\uD83D\uDE80"
    private lateinit var server: MockWebServer

    @Before
    fun setUp() {
        server = MockWebServer()
        server.start()
    }

    @After
    fun tearDown() {
        server.shutdown()
    }

    private fun hasLoneSurrogate(text: String): Boolean {
        for (i in text.indices) {
            val c = text[i]
            if (c.isHighSurrogate() && (i + 1 >= text.length || !text[i + 1].isLowSurrogate())) return true
            if (c.isLowSurrogate() && (i - 1 < 0 || !text[i - 1].isHighSurrogate())) return true
        }
        return false
    }

    @Test
    fun `model discovery and connection tester never split UTF-16 surrogate pairs on HTTP errors`() = runBlocking {
        val discoveryBody = "e".repeat(199) + rocket + "tail"
        server.enqueue(MockResponse().setResponseCode(500).setBody(discoveryBody))
        val provider = AgentProviderDefinition(
            id = "custom",
            name = "custom",
            baseUrl = server.url("/v1").toString(),
            modelsUrl = server.url("/v1/models").toString(),
            group = ProviderGroup.CUSTOM,
        )
        val discoveryErr = runCatching {
            AgentModelDiscovery(OkHttpClient()).discover(provider, server.url("/v1").toString(), "k")
        }.exceptionOrNull()
        assertTrue(discoveryErr is ModelDiscoveryResponseException)
        assertFalse("Lone surrogate in discovery error: ${discoveryErr!!.message}", hasLoneSurrogate(discoveryErr.message!!))

        val connBody = "x".repeat(239) + rocket + "more"
        server.enqueue(MockResponse().setResponseCode(502).setBody(connBody))
        val connErr = runCatching {
            AgentModelConnectionTester(OkHttpClient()).test(server.url("/v1").toString(), "", "k")
        }.exceptionOrNull()
        assertTrue(connErr is IllegalStateException)
        assertFalse("Lone surrogate in connection error: ${connErr!!.message}", hasLoneSurrogate(connErr.message!!))
    }
}

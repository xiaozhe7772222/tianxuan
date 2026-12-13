package top.wkbin.tianxuan.runtime.browser.hook

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class HookEventParserUnicodeTest {
    private val rocket = "\uD83D\uDE80"

    private fun hasLoneSurrogate(text: String): Boolean {
        for (i in text.indices) {
            val c = text[i]
            if (c.isHighSurrogate() && (i + 1 >= text.length || !text[i + 1].isLowSurrogate())) return true
            if (c.isLowSurrogate() && (i - 1 < 0 || !text[i - 1].isHighSurrogate())) return true
        }
        return false
    }

    @Test
    fun `header clamping at 4096 chars avoids splitting UTF-16 surrogate pair`() {
        val headerVal = "a".repeat(4095) + rocket + "tail"
        val raw = """
            {"v":1,"ts":123,"kind":"net_req","data":{"id":"1","url":"https://example.com","method":"GET","headers":{"x-note":"$headerVal"}}}
        """.trim()

        val parsed = HookEventParser.parse("tab-1", raw)
        assertTrue(parsed is HookEventParser.HookBridgeEvent.NetReq)
        val header = (parsed as HookEventParser.HookBridgeEvent.NetReq).headers.getValue("x-note")
        assertEquals(4095, header.length)
        assertFalse("Lone surrogate in parsed header", hasLoneSurrogate(header))
    }

    @Test
    fun `non scalar required fields are rejected and optional headers are ignored`() {
        assertNull(HookEventParser.parse("tab-1", """{"v":{},"kind":"ready"}"""))
        assertNull(HookEventParser.parse("tab-1", """{"v":1,"kind":[]}"""))

        val event = HookEventParser.parse(
            "tab-1",
            """{"v":1,"kind":"net_req","data":{"headers":{"bad":[],"good":"ok"}}}""",
        ) as HookEventParser.HookBridgeEvent.NetReq
        assertEquals(mapOf("good" to "ok"), event.headers)
    }

    @Test
    fun `event byte budget is enforced for multibyte UTF-8 strings`() {
        val data = "汉".repeat(175_000)
        assertNull(HookEventParser.parse("tab-1", """{"v":1,"kind":"ready","data":{"href":"$data"}}"""))
    }
}

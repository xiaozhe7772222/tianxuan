package top.wkbin.tianxuan.ui.chat

import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class MarkdownCacheTest {

    @Before
    fun setUp() {
        clearMarkdownCachesForTest()
    }

    @After
    fun tearDown() {
        clearMarkdownCachesForTest()
    }

    @Test
    fun `large cache keyed only by id must not reuse a different body`() {
        val key = "assistant:msg-1"
        val first = "# first body\n\nhello"
        val second = "# second body\n\ncompletely different"
        markdownBlocksPreview(first, key, largeCacheMinChars = 8)
        val reused = markdownBlocksPreview(second, key, largeCacheMinChars = 8)
        assertEquals("H1:second body\nP:completely different", reused)
        assertNotEquals(markdownBlocksPreview(first, key, largeCacheMinChars = 8), reused)
    }

    @Test
    fun `matching body with the same id is a cache hit`() {
        val key = "assistant:msg-2"
        val body = "# stable\n\nunchanged paragraph"
        val first = markdownBlocksPreview(body, key, largeCacheMinChars = 8)
        val second = markdownBlocksPreview(body, key, largeCacheMinChars = 8)
        assertEquals(first, second)
        assertEquals("H1:stable\nP:unchanged paragraph", second)
    }

    @Test
    fun `short messages stream by reparsing when the body grows`() {
        val key = "assistant:live"
        val first = markdownBlocksPreview("Hi", key, largeCacheMinChars = 10_000)
        val second = markdownBlocksPreview("Hi there", key, largeCacheMinChars = 10_000)
        assertEquals("P:Hi", first)
        assertEquals("P:Hi there", second)
    }

    @Test
    fun `long replies with the same id length and hash must not share stale headings`() {
        val key = "assistant:heading"
        val common = "\n\n```text\n" + "x".repeat(128_000) + "\n```"
        val first = "# Aa$common"
        val second = "# BB$common"
        assertEquals(first.length, second.length)
        assertEquals(first.hashCode(), second.hashCode())

        fun heading(body: String) = markdownBlocksPreview(body, key).substringBefore('\n')
        assertEquals("H1:Aa", heading(first))
        assertEquals("H1:BB", heading(second))
        assertEquals("H1:Aa", heading(first))
    }

    @Test
    fun `an equal hash edit in the middle of a long code block refreshes its content`() {
        val key = "assistant:code"
        val pad = "x".repeat(64_000)
        fun body(marker: String) = "```text\n$pad$marker$pad\n```"
        val first = body("Aa")
        val second = body("BB")
        assertEquals(first.length, second.length)
        assertEquals(first.hashCode(), second.hashCode())

        fun marker(body: String) = markdownBlocksPreview(body, key).removePrefix("C:text:").substring(64_000, 64_002)
        assertEquals("Aa", marker(first))
        assertEquals("BB", marker(second))
    }

    @Test
    fun `a fresh copy of the same long response stays consistent across cache keys`() {
        val first = "# 同文\n\n```text\n" + "x".repeat(128_000) + "\n```"
        val copy = first.toCharArray().concatToString()
        val initial = markdownBlocksPreview(first, "assistant:one")
        assertEquals("H1:同文", initial.substringBefore('\n'))
        assertEquals(initial, markdownBlocksPreview(copy, "assistant:one"))
        assertEquals(initial, markdownBlocksPreview(copy, "assistant:two"))
    }
}

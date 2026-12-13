package top.wkbin.tianxuan.core.common.text

import org.junit.Assert.assertEquals
import org.junit.Test

class SafeTextClipTest {
    private val rocket = "\uD83D\uDE80"

    @Test
    fun `safeTake and safeTakeLast avoid splitting UTF-16 surrogate pairs`() {
        val text = "ab${rocket}cd" // indices: 0:'a', 1:'b', 2:hi, 3:lo, 4:'c', 5:'d'

        assertEquals("ab", text.safeTake(3))
        assertEquals("ab$rocket", text.safeTake(4))
        assertEquals("", text.safeTake(0))
        assertEquals("", text.safeTake(-5))
        assertEquals(text, text.safeTake(99))

        assertEquals("cd", text.safeTakeLast(3))
        assertEquals("${rocket}cd", text.safeTakeLast(4))
        assertEquals("", text.safeTakeLast(0))
        assertEquals("", text.safeTakeLast(-2))
        assertEquals(text, text.safeTakeLast(99))
    }
}

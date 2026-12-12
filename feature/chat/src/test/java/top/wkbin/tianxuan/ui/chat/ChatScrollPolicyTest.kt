package top.wkbin.tianxuan.ui.chat

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test
import top.wkbin.tianxuan.ui.chat.ChatFollowMode.History
import top.wkbin.tianxuan.ui.chat.ChatFollowMode.Latest

class ChatScrollPolicyTest {
    @Test
    fun readingAnEarlierPartOfOneLongReplyPausesFollowing() {
        val mode = Latest.afterScroll(consumedY = 47f, atEnd = false)
        assertEquals(History, mode)
        // 只有一个条目也可能离尾端数屏，不能用“最后三个条目可见”当作贴底。
        assertNull(chatTailMove(mode, false, 1, 0, 2400, 600, 20))
    }

    @Test
    fun streamingAndOpeningKeyboardDoNotMoveHistory() {
        for (height in listOf(720, 640, 530, 380, 720)) {
            assertNull(chatTailMove(History, false, 12, 11, 1350, height, 20))
            assertNull(chatTailMove(History, false, 13, 11, 1470, height, 20))
        }
    }

    @Test
    fun manualReturnRequiresActualEndAndCorrectDirection() {
        assertEquals(History, History.afterScroll(consumedY = -85f, atEnd = false))
        assertEquals(History, History.afterScroll(consumedY = 0f, atEnd = true))
        assertEquals(Latest, History.afterScroll(consumedY = -1f, atEnd = true))
        assertEquals(History, Latest.afterScroll(consumedY = 1f, atEnd = true))
    }

    @Test
    fun followsMeasuredPixelsAndBottomPaddingNotTokenCount() {
        assertNull(chatTailMove(Latest, false, 2, 1, 570, 590, 20))
        assertEquals(ChatTailMove.Advance(1), chatTailMove(Latest, false, 2, 1, 571, 590, 20))
        assertEquals(ChatTailMove.Advance(200), chatTailMove(Latest, false, 2, 1, 570, 390, 20))
    }

    @Test
    fun missingTailIsPositionedBeforeMeasuringOversizedLastItem() {
        assertEquals(ChatTailMove.Jump(29), chatTailMove(Latest, false, 30, 4, 740, 600, 20))
        assertEquals(ChatTailMove.Advance(820), chatTailMove(Latest, false, 30, 29, 1400, 600, 20))
    }

    @Test
    fun noAutomaticMovementWhileDraggingOrFlinging() {
        assertNull(chatTailMove(Latest, true, 12, 2, 700, 600, 20))
        assertNull(chatTailMove(Latest, true, 12, 11, 700, 600, 20))
    }

    @Test
    fun emptyOrTransientLayoutsHaveNoTarget() {
        assertNull(chatTailMove(Latest, false, 0, -1, 0, 600, 20))
        assertNull(chatTailMove(Latest, false, 3, -1, 0, 600, 20))
        assertNull(chatTailMove(Latest, false, 3, 2, 300, 0, 20))
        assertNull(chatTailMove(Latest, false, 3, 3, 700, 600, 20))
        assertNull(chatTailMove(Latest, false, 1, 0, 200, 600, 20))
    }
}

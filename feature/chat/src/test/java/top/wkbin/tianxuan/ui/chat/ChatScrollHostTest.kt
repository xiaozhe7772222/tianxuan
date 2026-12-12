package top.wkbin.tianxuan.ui.chat

import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.swipeDown
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotSame
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import top.wkbin.tianxuan.feature.chat.R

/** 只用三项（其中一项数屏高），覆盖按末三项判断贴底会误判的场景。 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class ChatScrollHostTest {
    @get:Rule
    val compose = createComposeRule()

    private var session by mutableStateOf("first")
    private var viewport by mutableIntStateOf(232)
    private var replyHeight by mutableIntStateOf(840)
    private lateinit var state: ChatScrollState
    private lateinit var jumpLabel: String

    private fun render(direction: LayoutDirection = LayoutDirection.Ltr) {
        compose.setContent {
            CompositionLocalProvider(LocalLayoutDirection provides direction) {
                val scroll = rememberChatScrollState(session)
                val label = stringResource(R.string.chat_jump_to_latest)
                SideEffect {
                    state = scroll
                    jumpLabel = label
                }
                ChatScrollHost(scroll, active = true, modifier = Modifier.width(280.dp).height(viewport.dp)) {
                    LazyColumn(
                        modifier = Modifier.fillMaxSize().testTag("messages"),
                        state = scroll.listState,
                        contentPadding = PaddingValues(top = 4.dp, bottom = 20.dp),
                    ) {
                        item("same-first-id") { Spacer(Modifier.fillMaxWidth().height(48.dp)) }
                        item("reply") { Spacer(Modifier.fillMaxWidth().height(replyHeight.dp)) }
                        item("footer") { Spacer(Modifier.fillMaxWidth().height(4.dp)) }
                    }
                }
            }
        }
        assertFollowing()
    }

    private fun assertFollowing() {
        compose.runOnIdle {
            assertEquals(ChatFollowMode.Latest, state.mode)
            assertTrue(state.listState.canScrollBackward)
            assertFalse(state.listState.canScrollForward)
        }
    }

    private fun readHistory() {
        compose.onNodeWithTag("messages").performTouchInput { swipeDown() }
        compose.runOnIdle {
            assertEquals(ChatFollowMode.History, state.mode)
            assertTrue(state.listState.canScrollForward)
        }
        compose.onNodeWithText(jumpLabel).assertIsDisplayed()
    }

    private fun position() = compose.runOnIdle {
        state.listState.firstVisibleItemIndex to state.listState.firstVisibleItemScrollOffset
    }

    @Test
    fun streamingAndKeyboardResizeRespectReadingUntilExplicitJump() {
        render()
        compose.runOnIdle { replyHeight += 200 }
        assertFollowing()
        readHistory()
        val before = position()
        compose.runOnIdle { replyHeight += 260 }
        assertEquals(before, position())
        // 模拟 IME 打开后对话区可用高度缩小，不伪造设备键盘事件。
        compose.runOnIdle { viewport = 140 }
        assertEquals(before, position())
        compose.onNodeWithText(jumpLabel).performClick()
        assertFollowing()
        compose.onNodeWithText(jumpLabel).assertDoesNotExist()
    }

    @Test
    fun switchingSessionWithIdenticalFirstMessageResetsFollowInRtl() {
        render(LayoutDirection.Rtl)
        readHistory()
        val previous = compose.runOnIdle {
            session = "second"
            state
        }
        assertFollowing()
        compose.runOnIdle { assertNotSame(previous, state) }
        compose.onNodeWithText(jumpLabel).assertDoesNotExist()
    }
}

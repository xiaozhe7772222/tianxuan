package top.wkbin.tianxuan.ui.chat

import androidx.compose.foundation.gestures.scrollBy
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.MutableState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.input.nestedscroll.NestedScrollConnection
import androidx.compose.ui.input.nestedscroll.NestedScrollSource
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Velocity
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import top.wkbin.tianxuan.feature.chat.R
import top.wkbin.tianxuan.ui.components.RuntimeButton
import top.wkbin.tianxuan.ui.components.RuntimeIcon
import top.wkbin.tianxuan.ui.components.RuntimeIconName

/** 按真正的会话 id 分开滚动状态；旋转/切标签时位置与阅读模式一起保存。 */
@Composable
internal fun rememberChatScrollState(sessionId: String): ChatScrollState = key(sessionId) {
    val list = rememberLazyListState()
    val mode = rememberSaveable { mutableStateOf(ChatFollowMode.Latest) }
    remember(list, mode) { ChatScrollState(list, mode) }
}

internal class ChatScrollState(
    val listState: LazyListState,
    savedMode: MutableState<ChatFollowMode>,
) : NestedScrollConnection {
    var mode by savedMode
        private set

    fun followLatest() {
        mode = ChatFollowMode.Latest
    }

    suspend fun showHistory(index: Int) {
        mode = ChatFollowMode.History
        listState.safeScrollToItem(index, animated = true)
        if (!listState.canScrollForward) followLatest()
    }

    // 只看列表实际消费的竖向输入：点击、横划代码块、点输入框都不是“回到底部”。
    override fun onPostScroll(consumed: Offset, available: Offset, source: NestedScrollSource): Offset {
        if (source == NestedScrollSource.UserInput && listState.isScrollInProgress) {
            mode = mode.afterScroll(consumed.y, !listState.canScrollForward)
        }
        return Offset.Zero
    }

    override suspend fun onPostFling(consumed: Velocity, available: Velocity): Velocity {
        if (consumed.y < 0f && !listState.canScrollForward) followLatest()
        return Velocity.Zero
    }

    /** 等待真实布局完成，不猜键盘高度或流式刷新间隔。用户滑动可立即打断本次调整。 */
    suspend fun followLayout() {
        snapshotFlow {
            if (mode == ChatFollowMode.Latest && !listState.isScrollInProgress && listState.canScrollForward) {
                listState.layoutInfo
            } else null
        }.collect { layout ->
            val last = layout?.visibleItemsInfo?.lastOrNull() ?: return@collect
            val move = chatTailMove(
                mode = mode,
                scrolling = listState.isScrollInProgress,
                count = layout.totalItemsCount,
                lastVisibleIndex = last.index,
                lastVisibleEnd = last.offset + last.size,
                viewportEnd = layout.viewportEndOffset,
                afterPadding = layout.afterContentPadding,
            ) ?: return@collect
            try {
                when (move) {
                    is ChatTailMove.Jump -> listState.scrollToItem(move.index)
                    is ChatTailMove.Advance -> listState.scrollBy(move.pixels.toFloat())
                }
            } catch (interrupted: CancellationException) {
                // 手势抢占滚动不应终止后续订阅；会话切换导致的协程取消必须向上透传。
                currentCoroutineContext().ensureActive()
            }
        }
    }
}

/** 操作按钮覆盖在对话列表内部，不改变列表高度，不侵犯平板旁栏或下方输入区域。 */
@Composable
internal fun ChatScrollHost(
    state: ChatScrollState,
    active: Boolean,
    modifier: Modifier = Modifier,
    content: @Composable () -> Unit,
) {
    LaunchedEffect(state, active) {
        if (active) state.followLayout()
    }
    Box(modifier = if (active) modifier.nestedScroll(state) else modifier) {
        content()
        if (active && state.mode == ChatFollowMode.History && state.listState.canScrollForward) {
            RuntimeButton(
                onClick = state::followLatest,
                modifier = Modifier
                    .align(Alignment.BottomCenter)
                    .padding(horizontal = 8.dp, vertical = 6.dp)
                    .heightIn(min = 48.dp)
                    .semantics { role = Role.Button },
                tonal = true,
                contentPadding = PaddingValues(horizontal = 14.dp, vertical = 8.dp),
            ) {
                RuntimeIcon(RuntimeIconName.ChevronDown, modifier = Modifier.size(18.dp))
                Text(
                    text = stringResource(R.string.chat_jump_to_latest),
                    modifier = Modifier.padding(start = 6.dp),
                    style = MaterialTheme.typography.labelLarge,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
    }
}

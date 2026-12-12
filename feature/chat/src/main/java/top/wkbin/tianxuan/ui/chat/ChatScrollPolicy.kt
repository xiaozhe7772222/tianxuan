package top.wkbin.tianxuan.ui.chat

/**
 * 与 Compose 解耦。阅读意图只由操作改变，不能因为来了一个 token 或 IME 缩小视口而重新判断。
 * 正常顺序的竖向列表中，手指向下移动（正值）表示查看更早的内容。
 */
internal enum class ChatFollowMode {
    Latest, History;

    fun afterScroll(consumedY: Float, atEnd: Boolean): ChatFollowMode = when {
        consumedY > 0f -> History
        consumedY < 0f && atEnd -> Latest
        else -> this
    }
}

/** 末条还没进入视口先定位，已可见则只补齐被裁掉的像素（包括列表尾部留白）。 */
internal sealed interface ChatTailMove {
    data class Jump(val index: Int) : ChatTailMove
    data class Advance(val pixels: Int) : ChatTailMove
}

internal fun chatTailMove(
    mode: ChatFollowMode,
    scrolling: Boolean,
    count: Int,
    lastVisibleIndex: Int,
    lastVisibleEnd: Int,
    viewportEnd: Int,
    afterPadding: Int,
): ChatTailMove? {
    if (mode != ChatFollowMode.Latest || scrolling || viewportEnd <= 0) return null
    if (lastVisibleIndex !in 0 until count) return null
    if (lastVisibleIndex < count - 1) return ChatTailMove.Jump(count - 1)
    val clipped = lastVisibleEnd - (viewportEnd - afterPadding)
    return if (clipped > 0) ChatTailMove.Advance(clipped) else null
}

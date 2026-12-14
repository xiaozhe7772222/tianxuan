package top.wkbin.tianxuan.flutter

import androidx.lifecycle.LifecycleOwner
import com.termux.terminal.TerminalEmulator
import com.termux.terminal.TextStyle
import io.flutter.embedding.engine.FlutterEngine
import top.wkbin.tianxuan.runtime.terminal.TerminalSessionManager

/**
 * A user-requested snapshot, not another terminal client. Read Termux on its owner (main)
 * thread. Attaching a view or calling updateSize on an unmounted handle would implicitly
 * start a PTY. We do neither and never take over the native session callbacks.
 */
class LocalTerminalBridge private constructor(private val channel: ProjectReadChannel) : AutoCloseable {
    override fun close() = channel.close()

    companion object {
        fun attach(
            engine: FlutterEngine,
            workspaceBridge: WorkspaceBridge,
            terminalSessionManager: TerminalSessionManager,
            lifecycleOwner: LifecycleOwner,
        ) = LocalTerminalBridge(
            ProjectReadChannel(engine, "terminal", "readScreen", workspaceBridge, lifecycleOwner) { project ->
                val manager = terminalSessionManager
                val handle = manager.activeHandle.value ?: throw LocalReadFailure("no_session")
                val session = handle.termuxSession
                val emulator = session.emulator ?: throw LocalReadFailure("no_session")
                fun current(): Boolean = manager.activeId.value == handle.id &&
                    manager.activeHandle.value === handle && manager.handles.value.any { it === handle } &&
                    project.linuxPath != "/root" && handle.workingDirectory == project.linuxPath &&
                    session.emulator === emulator && session.pid > 0 && session.isRunning
                if (!current()) throw LocalReadFailure("no_session")
                LocalRead(readVisibleRows(emulator), ::current)
            },
        )
    }
}

/**
 * Only rows of the active emulator, never its transcript, environment, session id or title.
 * Plain text extraction ignores SGR conceal, so suppress whole rows with hidden/same-colour
 * cells rather than exposing concealed material or guessing how wide a grapheme is.
 */
internal fun readVisibleRows(emulator: TerminalEmulator): Map<String, Any> {
    val columns = emulator.mColumns
    val rows = emulator.mRows
    if (columns !in 1..400 || rows !in 1..200) throw LocalReadFailure("screen_limit")
    val screen = emulator.screen
    val palette = emulator.mColors.mCurrentColors
    fun rgb(color: Int) = (palette.getOrNull(color) ?: color) and 0x00ffffff
    val lines = ArrayList<String>(rows)
    val hidden = ArrayList<Int>()
    var budget = 96_000
    for (row in 0 until rows) {
        val concealed = (0 until columns).any { column ->
            val style = screen.getStyleAt(row, column)
            (TextStyle.decodeEffect(style) and TextStyle.CHARACTER_ATTRIBUTE_INVISIBLE) != 0 ||
                rgb(TextStyle.decodeForeColor(style)) == rgb(TextStyle.decodeBackColor(style))
        }
        val text = if (concealed) {
            hidden.add(row)
            ""
        } else {
            screen.getSelectedText(0, row, columns - 1, row, false, false)
        }
        budget -= text.length
        if (budget < 0) throw LocalReadFailure("screen_limit")
        lines.add(text)
    }
    return mapOf("columns" to columns, "lines" to lines, "hidden" to hidden)
}

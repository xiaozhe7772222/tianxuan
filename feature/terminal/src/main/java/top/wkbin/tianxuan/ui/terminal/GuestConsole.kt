package top.wkbin.tianxuan.ui.terminal

import android.content.Context
import android.graphics.Canvas
import android.graphics.Typeface
import android.text.InputType
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.View
import android.view.inputmethod.BaseInputConnection
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputConnection
import android.view.inputmethod.InputMethodManager
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import com.termux.terminal.KeyHandler
import com.termux.terminal.TerminalEmulator
import com.termux.terminal.TerminalOutput
import com.termux.terminal.TerminalSession
import com.termux.terminal.TerminalSessionClient
import com.termux.view.TerminalRenderer
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import top.wkbin.tianxuan.runtime.guest.GuestTerminal
import top.wkbin.tianxuan.ui.components.RuntimeTextButton
import kotlin.math.abs

internal sealed interface ManualAction {
    class Input(val bytes: ByteArray) : ManualAction
    class Resize(val columns: Int, val rows: Int) : ManualAction
}

/** A bounded, ordered manual input path. No bridge, local PTY launch, transcript logging or history. */
@Composable
internal fun GuestConsole(terminal: GuestTerminal, modifier: Modifier, onEnded: () -> Unit) {
    val context = LocalContext.current
    val actions = remember(terminal) { Channel<ManualAction>(128) }
    val view = remember(context, terminal) {
        GuestPtyView(context) { action ->
            // Do not drop a key in the middle of a command if the peer stalls.
            if (!actions.trySend(action).isSuccess) terminal.close()
        }
    }
    LaunchedEffect(view, terminal) {
        try {
            coroutineScope {
                val writer = launch(Dispatchers.IO) {
                    try {
                        for (action in actions) {
                            when (action) {
                                is ManualAction.Input -> terminal.write(action.bytes)
                                is ManualAction.Resize -> terminal.resize(action.columns, action.rows)
                            }
                        }
                    } finally {
                        terminal.close()
                    }
                }
                try {
                    val bytes = ByteArray(4096)
                    while (isActive) {
                        val count = withContext(Dispatchers.IO) { terminal.read(bytes) }
                        if (count < 0) break
                        view.append(bytes, count)
                    }
                } finally {
                    actions.cancel()
                    writer.cancel()
                    terminal.close()
                }
            }
        } catch (e: CancellationException) {
            throw e
        } catch (_: Exception) {
            // Display one terminal-ended status. Never log PTY contents or socket details.
        }
        if (isActive) onEnded()
    }
    Column(modifier) {
        Text(
            "起始目录 · ${terminal.target.project}",
            style = MaterialTheme.typography.labelMedium,
            modifier = Modifier.padding(horizontal = 12.dp, vertical = 6.dp),
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
        AndroidView(factory = { view }, modifier = Modifier.fillMaxWidth().weight(1f))
        Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState())) {
            listOf(
                "Esc" to "\u001b", "Tab" to "\t", "Ctrl+C" to "\u0003", "Enter" to "\r",
                "←" to "\u001b[D", "↑" to "\u001b[A", "↓" to "\u001b[B", "→" to "\u001b[C", "Ctrl+D" to "\u0004",
            ).forEach { (label, sequence) ->
                RuntimeTextButton(onClick = { view.send(sequence) }) {
                    Text(label, maxLines = 1, style = MaterialTheme.typography.labelSmall)
                }
            }
        }
    }
}

/** Reuse the bundled renderer, not TerminalSession: the latter would spawn local JNI / PRoot. */
internal class GuestPtyView(context: Context, private val emit: (ManualAction) -> Unit) : View(context) {
    private val renderer = TerminalRenderer((14 * resources.displayMetrics.density).toInt(), Typeface.MONOSPACE)
    private val emulator = TerminalEmulator(NoGuestSideEffects, 80, 24, 2048, NoGuestSideEffects)
    private var row = 0
    private var lastY = 0f
    private var scrolled = false

    init {
        isFocusable = true
        isFocusableInTouchMode = true
        isClickable = true
        isSaveEnabled = false
        importantForAutofill = IMPORTANT_FOR_AUTOFILL_NO_EXCLUDE_DESCENDANTS
        contentDescription = "DroidSpaces 手动终端"
        setBackgroundColor(android.graphics.Color.BLACK)
    }

    override fun onSizeChanged(w: Int, h: Int, oldw: Int, oldh: Int) {
        if (w <= 0 || h <= 0) return
        val columns = (w / renderer.fontWidth.coerceAtLeast(1f)).toInt().coerceIn(10, 320)
        val rows = (h / renderer.fontLineSpacing.coerceAtLeast(1)).coerceIn(2, 160)
        if (columns == emulator.mColumns && rows == emulator.mRows) return
        emulator.resize(columns, rows)
        row = 0
        emit(ManualAction.Resize(columns, rows))
    }

    fun append(bytes: ByteArray, count: Int) {
        emulator.append(bytes, count)
        if (row < 0) row = (row - emulator.scrollCounter).coerceIn(-emulator.screen.activeTranscriptRows, 0)
        emulator.clearScrollCounter()
        postInvalidateOnAnimation()
    }

    override fun onDraw(canvas: Canvas) = renderer.render(emulator, canvas, row, -1, -1, -1, -1)

    override fun onTouchEvent(event: MotionEvent): Boolean {
        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN -> {
                lastY = event.y
                scrolled = false
            }
            MotionEvent.ACTION_MOVE -> {
                val delta = ((lastY - event.y) / renderer.fontLineSpacing.coerceAtLeast(1)).toInt()
                if (abs(delta) >= 1) {
                    scrolled = true
                    row = (row + delta).coerceIn(-emulator.screen.activeTranscriptRows, 0)
                    lastY = event.y
                    invalidate()
                }
            }
            MotionEvent.ACTION_UP -> if (!scrolled) performClick()
        }
        return true
    }

    override fun performClick(): Boolean {
        super.performClick()
        requestFocus()
        context.getSystemService(InputMethodManager::class.java)?.showSoftInput(this, 0)
        return true
    }

    fun send(text: String) {
        if (text.isEmpty()) return
        row = 0
        invalidate()
        emit(ManualAction.Input(text.toByteArray()))
    }

    override fun onKeyDown(keyCode: Int, event: KeyEvent): Boolean {
        if (keyCode == KeyEvent.KEYCODE_BACK) return super.onKeyDown(keyCode, event)
        val modifiers = (if (event.isCtrlPressed) KeyHandler.KEYMOD_CTRL else 0) or
            (if (event.isAltPressed) KeyHandler.KEYMOD_ALT else 0) or
            (if (event.isShiftPressed) KeyHandler.KEYMOD_SHIFT else 0)
        val sequence = KeyHandler.getCode(keyCode, modifiers, emulator.isCursorKeysApplicationMode, emulator.isKeypadApplicationMode)
        if (sequence != null) {
            send(sequence)
            return true
        }
        if (event.isCtrlPressed && keyCode in KeyEvent.KEYCODE_A..KeyEvent.KEYCODE_Z) {
            send((keyCode - KeyEvent.KEYCODE_A + 1).toChar().toString())
            return true
        }
        val point = event.unicodeChar
        if (point <= 0 || !Character.isValidCodePoint(point)) return super.onKeyDown(keyCode, event)
        send(String(Character.toChars(point)))
        return true
    }

    override fun onCheckIsTextEditor() = true

    override fun onCreateInputConnection(outAttrs: EditorInfo): InputConnection {
        outAttrs.inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_VISIBLE_PASSWORD or
            InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS
        outAttrs.imeOptions = EditorInfo.IME_FLAG_NO_FULLSCREEN or EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING
        return object : BaseInputConnection(this, true) {
            override fun getTextBeforeCursor(n: Int, flags: Int) = "\u200B".repeat(n.coerceIn(1, 32))

            override fun commitText(text: CharSequence?, newCursorPosition: Int): Boolean {
                editable?.clear()
                val plain = text?.toString().orEmpty()
                if (plain == "\n" || plain == "\r") {
                    send("\r")
                } else if (plain.length <= 2048 && plain.none { it.isISOControl() }) {
                    send(plain)
                } else {
                    return false
                }
                return true
            }

            override fun finishComposingText(): Boolean = commitText(editable?.toString(), 1)
            override fun deleteSurroundingText(beforeLength: Int, afterLength: Int): Boolean {
                send("\u007f".repeat(beforeLength.coerceIn(0, 128)))
                return true
            }
            override fun deleteSurroundingTextInCodePoints(beforeLength: Int, afterLength: Int) =
                deleteSurroundingText(beforeLength, afterLength)
            override fun sendKeyEvent(event: KeyEvent): Boolean =
                event.action != KeyEvent.ACTION_DOWN || this@GuestPtyView.onKeyDown(event.keyCode, event)
        }
    }
}

/** Never let remote terminal control sequences read/write the Android clipboard or log data. */
private object NoGuestSideEffects : TerminalOutput(), TerminalSessionClient {
    override fun write(data: ByteArray, offset: Int, count: Int) = Unit
    override fun titleChanged(old: String?, new: String?) = Unit
    override fun onCopyTextToClipboard(text: String?) = Unit
    override fun onPasteTextFromClipboard() = Unit
    override fun onBell() = Unit
    override fun onColorsChanged() = Unit
    override fun onTextChanged(session: TerminalSession?) = Unit
    override fun onTitleChanged(session: TerminalSession?) = Unit
    override fun onSessionFinished(session: TerminalSession?) = Unit
    override fun onCopyTextToClipboard(session: TerminalSession?, text: String?) = Unit
    override fun onPasteTextFromClipboard(session: TerminalSession?) = Unit
    override fun onBell(session: TerminalSession?) = Unit
    override fun onColorsChanged(session: TerminalSession?) = Unit
    override fun onTerminalCursorStateChange(state: Boolean) = Unit
    override fun getTerminalCursorStyle(): Int? = null
    override fun logError(tag: String?, message: String?) = Unit
    override fun logWarn(tag: String?, message: String?) = Unit
    override fun logInfo(tag: String?, message: String?) = Unit
    override fun logDebug(tag: String?, message: String?) = Unit
    override fun logVerbose(tag: String?, message: String?) = Unit
    override fun logStackTraceWithMessage(tag: String?, message: String?, e: Exception?) = Unit
    override fun logStackTrace(tag: String?, e: Exception?) = Unit
}

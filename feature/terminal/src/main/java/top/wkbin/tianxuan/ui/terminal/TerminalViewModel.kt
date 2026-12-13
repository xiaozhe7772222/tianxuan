package top.wkbin.tianxuan.ui.terminal

import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEvent
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.isAltPressed
import androidx.compose.ui.input.key.isCtrlPressed
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.type
import androidx.compose.ui.input.key.utf16CodePoint
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import top.wkbin.tianxuan.core.datastore.TerminalPreferences
import top.wkbin.tianxuan.runtime.DistributionCatalog
import top.wkbin.tianxuan.runtime.WorkspaceManager
import top.wkbin.tianxuan.runtime.terminal.TerminalSessionClientRouter
import top.wkbin.tianxuan.runtime.terminal.TerminalSessionHandle
import top.wkbin.tianxuan.runtime.terminal.TerminalSessionManager
import android.content.Context
import top.wkbin.tianxuan.feature.terminal.R
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.flatMapLatest
import kotlinx.coroutines.flow.flowOf
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.launch

@OptIn(kotlinx.coroutines.ExperimentalCoroutinesApi::class)
class TerminalViewModel(
    private val context: Context,
    private val terminalManager: TerminalSessionManager,
    val sessionClientRouter: TerminalSessionClientRouter,
    private val workspaceManager: WorkspaceManager,
    private val settingsDataStore: TerminalPreferences,
    private val firstUseGuidePreferences: top.wkbin.tianxuan.core.datastore.FirstUseGuidePreferences,
    private val linuxRuntime: top.wkbin.tianxuan.runtime.LinuxRuntime,
) : ViewModel() {
    val restoreFailures = terminalManager.restoreFailures

    val firstUseGuidesShown: StateFlow<Set<String>> = firstUseGuidePreferences.firstUseGuidesShown
        .stateIn(viewModelScope, SharingStarted.Eagerly, emptySet())

    fun markFirstUseGuideShown(id: String) {
        viewModelScope.launch { firstUseGuidePreferences.markFirstUseGuideShown(id) }
    }

    val installedDistros = linuxRuntime.installedDistros
    val activeDistroId = linuxRuntime.activeDistroId

    val handles: StateFlow<List<TerminalSessionHandle>> = terminalManager.handles
    val activeId: StateFlow<String?> = terminalManager.activeId

    private val activeHandle: Flow<TerminalSessionHandle?> = terminalManager.activeHandle

    val distributionName: StateFlow<String> = activeHandle
        .flatMapLatest { handle ->
            val distroId = handle?.distributionId ?: linuxRuntime.activeDistroId.value
            flowOf(DistributionCatalog.require(distroId).displayName)
        }
        .stateIn(viewModelScope, SharingStarted.Eagerly, context.getString(R.string.terminal_loading))

    val terminalFontSize: StateFlow<Int> = settingsDataStore.terminalFontSize
        .stateIn(viewModelScope, SharingStarted.Eagerly, 13)

    val terminalColorScheme: StateFlow<String> = settingsDataStore.terminalColorScheme
        .stateIn(viewModelScope, SharingStarted.Eagerly, "obsidian")

    val terminalHapticsEnabled: StateFlow<Boolean> = settingsDataStore.terminalHapticsEnabled
        .stateIn(viewModelScope, SharingStarted.Eagerly, true)

    private val _error = MutableStateFlow<String?>(null)
    val error: StateFlow<String?> = _error.asStateFlow()

    /** The screen owns cancellation: a later tablet split-view route supersedes this one. */
    suspend fun initialize(project: String, distro: String): Boolean {
        val fallback = if (project.isBlank()) R.string.terminal_error_start else R.string.terminal_error_workspace_start
        return runAction(fallback) {
            if (project.isBlank()) terminalManager.ensureActive()
            else terminalManager.openOrSwitchToProject(project, distributionId = distro)
        }
    }

    private suspend fun runAction(fallback: Int, action: suspend () -> Unit): Boolean {
        _error.value = null
        return try {
            action()
            true
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (failure: Exception) {
            _error.value = failure.message ?: context.getString(fallback)
            false
        }
    }

    fun retryFailedRestorations() {
        viewModelScope.launch { runAction(R.string.terminal_error_start) { terminalManager.retryFailedRestorations() } }
    }

    fun forgetFailedRestoration(id: String) {
        viewModelScope.launch { runAction(R.string.terminal_error_close_session) { terminalManager.removeFailedRestoration(id) } }
    }

    private fun activeIdOrNull(): String? = terminalManager.activeId.value?.takeIf { id ->
        terminalManager.handles.value.any { it.id == id }
    }

    fun sendText(text: String) {
        if (text.isEmpty()) return
        activeIdOrNull()?.let { terminalManager.write(it, text.toByteArray(Charsets.UTF_8)) }
    }

    fun pasteText(text: String) {
        if (text.isEmpty()) return
        activeIdOrNull()?.let { terminalManager.paste(it, text) }
    }

    fun setTerminalFontSize(sizeSp: Int) {
        viewModelScope.launch { settingsDataStore.setTerminalFontSize(sizeSp) }
    }

    fun interrupt() {
        activeIdOrNull()?.let { terminalManager.interrupt(it) }
    }

    fun onTerminalKey(event: KeyEvent): Boolean {
        if (event.type != KeyEventType.KeyDown) return false
        val ctrl = event.isCtrlPressed
        val alt = event.isAltPressed
        val codePoint = event.utf16CodePoint
        val bytes: ByteArray? = when {
            ctrl && codePoint in 'a'.code..'z'.code -> byteArrayOf((codePoint - 96).toByte())
            ctrl && event.key == Key.Spacebar -> byteArrayOf(0)
            event.key == Key.DirectionUp -> seq(if (alt) "\u001B\u001B[A" else "\u001B[A]")
            event.key == Key.DirectionDown -> seq(if (alt) "\u001B\u001B[B" else "\u001B[B]")
            event.key == Key.DirectionLeft -> seq(if (alt) "\u001B\u001B[D" else "\u001B[D]")
            event.key == Key.DirectionRight -> seq(if (alt) "\u001B\u001B[C" else "\u001B[C]")
            event.key == Key.MoveHome -> seq("\u001B[1~")
            event.key == Key.MoveEnd -> seq("\u001B[4~")
            event.key == Key.PageUp -> seq("\u001B[5~")
            event.key == Key.PageDown -> seq("\u001B[6~")
            event.key == Key.Delete -> seq("\u001B[3~")
            event.key == Key.Insert -> seq("\u001B[2~")
            event.key == Key.Tab -> byteArrayOf(9)
            event.key == Key.Backspace -> byteArrayOf(0x7f)
            event.key == Key.Enter -> byteArrayOf(13)
            event.key == Key.Escape -> byteArrayOf(27)
            codePoint in 0x20..0x7e || codePoint > 0x7f ->
                ((if (alt) "\u001B" else "") + codePoint.toChar()).toByteArray(Charsets.UTF_8)
            else -> null
        }
        if (bytes != null) {
            activeIdOrNull()?.let { terminalManager.write(it, bytes) }
            return true
        }
        return false
    }

    private fun seq(value: String): ByteArray = value.toByteArray(Charsets.UTF_8)

    val workspaces: StateFlow<List<top.wkbin.tianxuan.runtime.WorkspaceProject>> = workspaceManager.observeProjects()
        .stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), emptyList())

    fun createSession(label: String = "", workingDirectory: String = "/root", distroId: String? = null) {
        viewModelScope.launch {
            runAction(R.string.terminal_error_create_session) {
                val targetDistro = distroId?.takeIf { it.isNotBlank() } ?: activeDistroId.value
                val distroShortName = DistributionCatalog.require(targetDistro).id.replaceFirstChar { it.uppercase() }
                val finalLabel = label.trim().ifBlank { "$distroShortName ${handles.value.size + 1}" }
                terminalManager.createSession(
                    label = finalLabel,
                    workingDirectory = workingDirectory,
                    distributionId = targetDistro,
                )
            }
        }
    }

    fun switchSession(id: String) {
        viewModelScope.launch { runAction(R.string.terminal_error_start) { terminalManager.switchTo(id) } }
    }

    fun closeSession(id: String, onResult: ((Boolean) -> Unit)? = null) {
        viewModelScope.launch {
            val success = runAction(R.string.terminal_error_close_session) { terminalManager.closeSession(id) }
            onResult?.invoke(success)
        }
    }

    fun clearError() {
        _error.value = null
    }
}

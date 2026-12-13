package top.wkbin.tianxuan.runtime.terminal

import com.termux.terminal.TerminalSession
import java.util.UUID
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import top.wkbin.tianxuan.core.database.TerminalSessionEntity
import top.wkbin.tianxuan.core.database.TerminalSessionRepository
import top.wkbin.tianxuan.core.database.WorkspaceRepository
import top.wkbin.tianxuan.runtime.LinuxRuntime
import top.wkbin.tianxuan.runtime.WorkspaceManager
import top.wkbin.tianxuan.runtime.shell.SessionConfig

class TerminalSessionHandle internal constructor(
    val id: String,
    val label: String,
    val workingDirectory: String,
    val distributionId: String,
    internal val process: TerminalProcess,
) {
    val termuxSession: TerminalSession get() = process.session
    val isAlive: Boolean get() = process.isAlive
}

data class TerminalRestoreFailure(val id: String, val label: String, val message: String)

/**
 * Local session lifecycle, adapting TaiXu v1.18.0's recovery and process ownership model.
 * The mutex covers lookup, launch, persistence and publication as one operation. No shell
 * is silently substituted for a failed project lookup or an unavailable distribution.
 */
class TerminalSessionManager internal constructor(
    private val terminalSessionDao: TerminalSessionRepository,
    private val activeDistro: () -> String,
    private val installed: (String) -> Boolean,
    private val resolveProject: suspend (String) -> String,
    private val launch: suspend (SessionConfig, String) -> TerminalProcess,
) {
    constructor(
        linuxRuntime: LinuxRuntime,
        terminalSessionDao: TerminalSessionRepository,
        sessionClientRouter: TerminalSessionClientRouter,
        workspaceRepository: WorkspaceRepository,
    ) : this(
        terminalSessionDao = terminalSessionDao,
        activeDistro = { linuxRuntime.activeDistroId.value },
        installed = { distro -> linuxRuntime.installedDistros.value.any { it.id.equals(distro, ignoreCase = true) } },
        resolveProject = { reference ->
            withContext(Dispatchers.IO) {
                TerminalWorkspace(linuxRuntime.workspacePath(), WorkspaceManager.SHARED_STORAGE_ROOT)
                    .resolve(reference, workspaceRepository.listAll())
            }
        },
        launch = { config, distro ->
            val spec = linuxRuntime.buildInteractiveLaunch(config, distro)
            withContext(Dispatchers.IO) {
                TerminalWorkspace(linuxRuntime.workspacePath(), WorkspaceManager.SHARED_STORAGE_ROOT)
                    .verifyProjectMount(config.workingDirectory, spec.arguments)
            }
            LocalTerminalProcess(spec, sessionClientRouter)
        },
    )

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
    private val lifecycle = Mutex()
    private var restoredOnce = false
    private val _handles = MutableStateFlow<List<TerminalSessionHandle>>(emptyList())
    val handles: StateFlow<List<TerminalSessionHandle>> = _handles.asStateFlow()
    private val _activeId = MutableStateFlow<String?>(null)
    val activeId: StateFlow<String?> = _activeId.asStateFlow()
    private val _restoreFailures = MutableStateFlow<List<TerminalRestoreFailure>>(emptyList())
    val restoreFailures: StateFlow<List<TerminalRestoreFailure>> = _restoreFailures.asStateFlow()

    val activeHandle: StateFlow<TerminalSessionHandle?> =
        combine(_handles, _activeId) { handles, id -> handles.firstOrNull { it.id == id } }
            .stateIn(scope, SharingStarted.Eagerly, null)

    private fun targetDistro(request: String?): String {
        val distro = (request?.takeIf { it.isNotBlank() } ?: activeDistro()).trim().lowercase()
        check(distro.isNotEmpty() && installed(distro)) { "终端发行版未安装或不可用：$distro" }
        return distro
    }

    private suspend fun validateDirectory(directory: String, reference: String = directory) {
        if (directory == DEFAULT_CWD) return
        check(directory.startsWith('/') && resolveProject(reference) == directory) { "终端工作区目录已变化" }
    }

    private suspend fun restoreLocked() {
        val survivors = _handles.value.filter { it.isAlive }
        if (survivors.size != _handles.value.size) {
            _handles.value = survivors
            if (survivors.none { it.id == _activeId.value }) _activeId.value = survivors.firstOrNull()?.id
            restoredOnce = false
        }
        if (restoredOnce) return
        val failures = mutableListOf<TerminalRestoreFailure>()
        for (row in terminalSessionDao.listAll()) {
            if (_handles.value.any { it.id == row.id }) continue
            try {
                require(row.distributionId.isNotBlank()) { "终端未记录发行版" }
                val distro = targetDistro(row.distributionId)
                // Restore never rewrites creation time, order or a failed user's saved record.
                publishLocked(row.copy(distributionId = distro), persist = false)
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (failure: Exception) {
                failures += TerminalRestoreFailure(row.id, row.label, failure.message?.take(180) ?: "恢复失败")
            }
        }
        _restoreFailures.value = failures
        restoredOnce = true
    }

    suspend fun ensureActive(initialWorkingDirectory: String = DEFAULT_CWD) = lifecycle.withLock {
        val target = targetDistro(null)
        restoreLocked()
        val active = _handles.value.firstOrNull { it.id == _activeId.value && it.distributionId == target }
            ?: _handles.value.firstOrNull { it.distributionId == target }
        if (active != null) {
            validateDirectory(active.workingDirectory)
            targetDistro(active.distributionId)
            _activeId.value = active.id
        } else {
            createLocked("会话 ${_handles.value.size + 1}", initialWorkingDirectory, target)
        }
        Unit
    }

    suspend fun openOrSwitchToProject(
        project: String,
        workingDirectory: String? = null,
        distributionId: String? = null,
    ): TerminalSessionHandle = lifecycle.withLock {
        val target = targetDistro(distributionId)
        val directory = resolveProject(project)
        check(directory != DEFAULT_CWD && (workingDirectory == null || directory == workingDirectory)) {
            "项目与终端目录不匹配"
        }
        restoreLocked()
        // A name can be rebound while restoring other sessions, even if the old path still exists.
        validateDirectory(directory, project)
        targetDistro(target)
        currentCoroutineContext().ensureActive()
        val existing = _handles.value.firstOrNull {
            it.isAlive && it.distributionId == target && it.workingDirectory == directory
        }
        if (existing != null) {
            _activeId.value = existing.id
            existing
        } else {
            createLocked(project, directory, target, reference = project)
        }
    }

    suspend fun createSession(
        label: String = "会话 ${_handles.value.size + 1}",
        workingDirectory: String = DEFAULT_CWD,
        distributionId: String? = null,
    ): TerminalSessionHandle = lifecycle.withLock {
        createLocked(label, workingDirectory, targetDistro(distributionId))
    }

    private suspend fun createLocked(
        label: String, directory: String, distro: String, reference: String = directory,
    ): TerminalSessionHandle {
        val row = TerminalSessionEntity(
            id = UUID.randomUUID().toString(), label = label, workingDirectory = directory,
            distributionId = distro, createdAt = System.currentTimeMillis(), sortOrder = terminalSessionDao.nextOrder(),
        )
        return publishLocked(row, persist = true, reference = reference).also { _activeId.value = it.id }
    }

    private suspend fun publishLocked(
        row: TerminalSessionEntity, persist: Boolean, reference: String = row.workingDirectory,
    ): TerminalSessionHandle {
        validateDirectory(row.workingDirectory, reference)
        val process = launch(SessionConfig(workingDirectory = row.workingDirectory, showBanner = true), row.distributionId)
        var attemptedInsert = false
        try {
            currentCoroutineContext().ensureActive()
            if (persist) {
                attemptedInsert = true
                terminalSessionDao.upsert(row)
            }
            // Preparing a launch and persisting it both suspend. A project or distro can
            // disappear in the meantime; roll back before a view can start the PTY.
            validateDirectory(row.workingDirectory, reference)
            targetDistro(row.distributionId)
            currentCoroutineContext().ensureActive()
            val handle = TerminalSessionHandle(row.id, row.label, row.workingDirectory, row.distributionId, process)
            _handles.value = _handles.value + handle
            return handle
        } catch (failure: Throwable) {
            withContext(NonCancellable) {
                runCatching { process.finish() }.exceptionOrNull()?.let(failure::addSuppressed)
                if (attemptedInsert) runCatching { terminalSessionDao.delete(row.id) }
                    .exceptionOrNull()?.let(failure::addSuppressed)
            }
            throw failure
        }
    }

    suspend fun switchTo(id: String) = lifecycle.withLock {
        val target = _handles.value.firstOrNull { it.id == id && it.isAlive } ?: error("终端会话已结束")
        validateDirectory(target.workingDirectory)
        targetDistro(target.distributionId)
        _activeId.value = id
    }

    suspend fun retryFailedRestorations() = lifecycle.withLock {
        restoredOnce = false
        restoreLocked()
        if (_activeId.value == null) _activeId.value = _handles.value.firstOrNull()?.id
    }

    suspend fun removeFailedRestoration(id: String) = lifecycle.withLock {
        check(_restoreFailures.value.any { it.id == id } && _handles.value.none { it.id == id }) {
            "只能移除未恢复的终端记录"
        }
        terminalSessionDao.delete(id)
        _restoreFailures.value = _restoreFailures.value.filterNot { it.id == id }
    }

    private suspend fun releaseLocked(handle: TerminalSessionHandle) {
        handle.process.finish()
        terminalSessionDao.delete(handle.id)
        _handles.value = _handles.value.filterNot { it.id == handle.id }
        if (_activeId.value == handle.id) _activeId.value = _handles.value.lastOrNull()?.id
    }

    suspend fun closeSession(id: String) = lifecycle.withLock {
        val handle = _handles.value.find { it.id == id } ?: return@withLock
        withContext(NonCancellable) { releaseLocked(handle) }
        if (_handles.value.isEmpty()) {
            createLocked(handle.label, handle.workingDirectory, targetDistro(handle.distributionId))
        }
        Unit
    }

    suspend fun closeAllSessions() = lifecycle.withLock {
        withContext(NonCancellable) {
            val failures = mutableListOf<Exception>()
            for (handle in _handles.value) {
                try { releaseLocked(handle) } catch (failure: Exception) { failures += failure }
            }
            if (failures.isNotEmpty()) {
                val first = failures.first()
                failures.drop(1).forEach(first::addSuppressed)
                throw first
            }
            terminalSessionDao.deleteAll()
            _restoreFailures.value = emptyList()
            _activeId.value = null
            restoredOnce = false
        }
    }

    fun write(id: String, data: ByteArray) {
        _handles.value.firstOrNull { it.id == id && it.isAlive }?.process?.write(data)
    }

    fun paste(id: String, text: String) = write(id, text.toByteArray(Charsets.UTF_8))
    fun interrupt(id: String) = write(id, byteArrayOf(3))

    private companion object {
        const val DEFAULT_CWD = "/root"
    }
}

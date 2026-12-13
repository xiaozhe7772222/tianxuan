package top.wkbin.tianxuan.ui.workspace

import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.launch
import top.wkbin.tianxuan.core.common.result.AppResult
import top.wkbin.tianxuan.runtime.WorkspaceEditConflict
import top.wkbin.tianxuan.runtime.WorkspaceEditorLimit
import top.wkbin.tianxuan.runtime.WorkspaceTextDocument

/** Owned by one ViewModel on the main dispatcher; filesystem operations supply their own IO context. */
internal class WorkspaceFileRequests<T>(
    private val scope: CoroutineScope,
    private val accessLimited: suspend (String) -> Boolean,
    private val list: suspend (String, String) -> AppResult<List<T>>,
    private val read: suspend (String, String) -> AppResult<WorkspaceTextDocument>,
    private val failed: (Operation, String?) -> Unit,
    private val saved: () -> Unit,
) {
    enum class Operation { LIST, READ, WRITE, CONFLICT, LIMIT }
    private data class FileKey(val project: String, val path: String)
    private class Document(val key: FileKey) {
        var version: WorkspaceTextDocument? = null
        val loaded get() = version != null
        val original get() = version?.text.orEmpty()
        var draft = ""
    }

    private var listing: Any? = null
    private var document: Document? = null
    private val pendingWrites = mutableMapOf<FileKey, Job>()

    val items = MutableStateFlow<List<T>>(emptyList())
    val loading = MutableStateFlow(false)
    val limited = MutableStateFlow(false)
    val openedPath = MutableStateFlow<String?>(null)
    val extension = MutableStateFlow("")
    val content = MutableStateFlow("")
    val revision = MutableStateFlow(0L)
    val dirty = MutableStateFlow(false)
    val saving = MutableStateFlow(false)

    /** A fresh token also disambiguates A → B → A and multiple refreshes of the same folder. */
    fun refresh(project: String, path: String) {
        val ticket = Any()
        listing = ticket
        loading.value = true
        items.value = emptyList()
        limited.value = false
        scope.launch {
            try {
                val restricted = accessLimited(project)
                if (listing !== ticket) return@launch
                limited.value = restricted
                val result = list(project, path)
                if (listing !== ticket) return@launch
                when (result) {
                    is AppResult.Success -> items.value = result.data
                    is AppResult.Failure -> failed(Operation.LIST, result.error.message)
                }
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (_: Exception) {
                if (listing === ticket) failed(Operation.LIST, null)
            } finally {
                if (listing === ticket) {
                    listing = null
                    loading.value = document?.loaded == false
                }
            }
        }
    }

    fun open(project: String, path: String) {
        val key = FileKey(project, path)
        val existing = document
        if (existing?.key == key && existing.loaded) {
            // Recreating the editor must not reload over the in-memory draft.
            content.value = existing.draft
            revision.value++
            return
        }
        listing = null
        val next = Document(key)
        document = next
        loading.value = true
        openedPath.value = path
        extension.value = path.substringAfterLast('.', "")
        content.value = ""
        revision.value++ // A failed asynchronous read must not leave the previous file visible.
        dirty.value = false
        saving.value = false
        scope.launch {
            try {
                // Reopening the same path waits for its previous write, not unrelated files.
                pendingWrites[key]?.join()
                if (document !== next) return@launch
                val result = read(project, path)
                if (document !== next) return@launch
                when (result) {
                    is AppResult.Success -> {
                        next.version = result.data
                        reset()
                    }
                    is AppResult.Failure -> report(Operation.READ, result)
                }
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (_: Exception) {
                if (document === next) failed(Operation.READ, null)
            } finally {
                if (document === next) {
                    if (!next.loaded) {
                        document = null
                        openedPath.value = null
                    }
                    loading.value = listing != null
                }
            }
        }
    }

    fun change(text: String) {
        val current = document?.takeIf { it.loaded } ?: return
        current.draft = text
        dirty.value = text != current.original
    }

    fun reset() {
        val current = document?.takeIf { it.loaded } ?: return
        change(current.original)
        content.value = current.original
        revision.value++
    }

    fun save(text: String?, onSuccess: (() -> Unit)?) {
        val current = document?.takeIf { it.loaded } ?: return
        if (saving.value) return
        val key = current.key
        val base = current.version ?: return
        val snapshot = text ?: current.draft // An empty document is a valid edit.
        change(snapshot)
        saving.value = true
        val job = scope.launch(start = CoroutineStart.LAZY) {
            try {
                val result = try {
                    base.save(snapshot)
                } catch (cancelled: CancellationException) {
                    throw cancelled
                } catch (_: Exception) {
                    if (document === current) failed(Operation.WRITE, null)
                    return@launch
                }
                if (document !== current) return@launch
                when (result) {
                    is AppResult.Success -> {
                        current.version = result.data
                        content.value = current.draft
                        dirty.value = current.draft != snapshot
                        if (!dirty.value) {
                            saved()
                            onSuccess?.invoke()
                        }
                    }
                    is AppResult.Failure -> report(Operation.WRITE, result)
                }
            } finally {
                pendingWrites.remove(key)
                if (document === current) saving.value = false
            }
        }
        pendingWrites[key] = job
        job.start()
    }

    private fun report(operation: Operation, result: AppResult.Failure) {
        when (result.error.cause) {
            is WorkspaceEditConflict -> failed(Operation.CONFLICT, null)
            is WorkspaceEditorLimit -> failed(Operation.LIMIT, null)
            else -> failed(operation, result.error.message)
        }
    }

    fun close() {
        document = null
        openedPath.value = null
        extension.value = ""
        content.value = ""
        dirty.value = false
        saving.value = false
        loading.value = listing != null
    }
}

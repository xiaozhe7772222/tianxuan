package top.wkbin.tianxuan.flutter

import java.util.UUID
import top.wkbin.tianxuan.runtime.WorkspaceManager

/** Only last-screen capabilities are accepted. No path, URI, project alias or raw command. */
internal sealed interface WorkspaceAction {
    data class Select(val projectId: String) : WorkspaceAction
    data class Open(val entryId: String) : WorkspaceAction
    data class Save(val previewId: String, val text: String) : WorkspaceAction
    data object Refresh : WorkspaceAction
    data object Back : WorkspaceAction
    data object Next : WorkspaceAction
    data object Previous : WorkspaceAction
}

internal data class WorkspaceRequest(val session: String, val revision: Long, val action: WorkspaceAction) {
    companion object {
        const val VERSION = 1
        private val token = Regex("[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}")
        private val common = setOf("v", "session", "revision")

        fun decode(method: String, data: Any?): WorkspaceRequest? {
            val fields = data as? Map<*, *> ?: return null
            if (fields["v"] != VERSION) return null
            fun id(key: String) = (fields[key] as? String)?.takeIf { it.length == 36 && token.matches(it) }
            val session = id("session") ?: return null
            val revision = when (val raw = fields["revision"]) {
                is Int -> raw.toLong()
                is Long -> raw
                else -> return null
            }
            if (revision < 1) return null
            val keys = when (method) {
                "select" -> common + "projectId"
                "open" -> common + "entryId"
                "save" -> common + setOf("previewId", "text")
                else -> common
            }
            if (fields.keys != keys) return null
            val action = when (method) {
                "select" -> WorkspaceAction.Select(id("projectId") ?: return null)
                "open" -> WorkspaceAction.Open(id("entryId") ?: return null)
                "save" -> {
                    val text = fields["text"] as? String ?: return null
                    if (text.length > WorkspaceManager.MAX_FILE_WRITE_CHARS) return null
                    WorkspaceAction.Save(id("previewId") ?: return null, text)
                }
                "refresh" -> WorkspaceAction.Refresh
                "back" -> WorkspaceAction.Back
                "next" -> WorkspaceAction.Next
                "previous" -> WorkspaceAction.Previous
                else -> return null
            }
            return WorkspaceRequest(session, revision, action)
        }
    }
}

internal fun workspaceToken() = UUID.randomUUID().toString()
internal enum class WorkspaceIssue {
    STALE, CHANGED, ACCESS, READ, WRITE, CONFLICT, LIMIT, UNAVAILABLE
}
internal class WorkspaceRejected(val issue: WorkspaceIssue) : Exception()
internal fun reject(issue: WorkspaceIssue): Nothing = throw WorkspaceRejected(issue)

internal data class ProjectRow(val id: String, val name: String, val type: String, val shared: Boolean)
internal data class EntryRow(val id: String, val name: String, val directory: Boolean, val bytes: Long)
internal data class PreviewRow(val id: String, val name: String, val text: String)

internal data class WorkspaceFrame(
    val session: String,
    val revision: Long,
    val projects: List<ProjectRow>,
    val selectedId: String?,
    val folders: List<String>,
    val entries: List<EntryRow>,
    val page: Int,
    val hasNext: Boolean,
    val preview: PreviewRow?,
    val issue: WorkspaceIssue?,
) {
    /** Whitelist display fields. Never forward a throwable, host path, raw entity or URI. */
    fun encode(): Map<String, Any?> = mapOf(
        "v" to WorkspaceRequest.VERSION,
        "session" to session,
        "revision" to revision,
        "projects" to projects.map {
            mapOf("id" to it.id, "name" to it.name, "type" to it.type, "shared" to it.shared)
        },
        "selectedId" to selectedId,
        "folders" to folders,
        "entries" to entries.map {
            mapOf("id" to it.id, "name" to it.name, "directory" to it.directory, "bytes" to it.bytes)
        },
        "page" to page,
        "hasNext" to hasNext,
        "preview" to preview?.let { mapOf("id" to it.id, "name" to it.name, "text" to it.text) },
        "error" to issue?.name,
    )
}

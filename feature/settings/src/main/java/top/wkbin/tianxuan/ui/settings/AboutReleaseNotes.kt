package top.wkbin.tianxuan.ui.settings

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

internal fun isWorkbenchPreview(packageName: String): Boolean = packageName.endsWith(".workbench")

/**
 * Workbench has a different release tag and signing channel. The stable resolver strips
 * prerelease suffixes, so never give it a preview version, not even as a fallback.
 */
internal suspend fun loadAboutReleaseNotes(
    packageName: String,
    versionName: String,
    readBundled: () -> String,
    fetchStable: suspend (String) -> String,
    publish: (String?) -> Unit,
) {
    val bundled = withContext(Dispatchers.IO) { readBundled() }
    if (isWorkbenchPreview(packageName)) {
        publish(workbenchNotes(bundled, versionName))
        return
    }
    if (bundled.isNotBlank()) publish(bundled)
    val notes = fetchStable(versionName)
    if (notes.isNotBlank()) publish(notes)
}

/** Only the current top-level section, never notes from older or differently named builds. */
internal fun workbenchNotes(markdown: String, installedVersion: String): String? {
    val version = installedVersion.removeSuffix("-workbench").removePrefix("v")
    if (version.isBlank() || version == "unknown") return null
    val text = markdown.removePrefix("\uFEFF").trimStart()
    val title = text.lineSequence().first()
    if (!title.contains("工作台") && !title.contains("workbench", ignoreCase = true)) return null
    val exactVersion = Regex("""(?<![\w.-])(?:workbench-)?v?${Regex.escape(version)}(?:-workbench)?(?![\w.-])""")
    if (!title.startsWith("# ") || !exactVersion.containsMatchIn(title)) return null
    return text.lineSequence().drop(1).takeWhile { !it.startsWith("# ") }
        .joinToString("\n").trim().removeSuffix("---").trim().takeIf { it.isNotBlank() }
}

package top.wkbin.tianxuan.ui.settings

import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class AboutReleaseNotesTest {
    private val preview = "top.wkbin.tianxuan.workbench"
    private val version = "0.41.0-workbench"

    @Test fun previewLoadsOnlyItsOwnSectionAndNeverAsksTheStableResolver() = runBlocking {
        val updates = mutableListOf<String?>()
        val markdown = "\uFEFF# 天玄 · TianXuan 0.41.0 工作台预览\r\n\r\n- 首页\r\n## 细节\r\n- 七星\r\n\r\n---\r\n\r\n# 天玄 0.39.0\n- 旧版本"
        loadAboutReleaseNotes(preview, version, { markdown }, { error("No stable network reads") }) { updates += it }
        assertEquals(listOf("- 首页\n## 细节\n- 七星"), updates)
        assertEquals("New", workbenchNotes("# workbench-v0.41.0\nNew", version))
        assertEquals("New", workbenchNotes("# TianXuan v0.41.0-workbench\nNew", version))
    }

    @Test fun staleOrMissingNotesDoNotFallBackToStableOrAnOlderBuild() = runBlocking {
        for (heading in listOf(
            "", "# TianXuan v0.41.0", "# TianXuan 0.39.0 工作台预览",
            "# Workbench 10.41.0", "# Workbench 0.41.01", "# Workbench 0.41.0-rc1",
        )) {
            val updates = mutableListOf<String?>()
            loadAboutReleaseNotes(
                preview, version, { "$heading\nNot the current preview" }, { error("No stable fallback") },
            ) { updates += it }
            assertEquals(listOf<String?>(null), updates)
        }
        assertNull(workbenchNotes("# Workbench v0.41.0\n", version))
        assertNull(workbenchNotes("# Workbench unknown\nUnknown", "unknown"))
    }

    @Test fun nonWorkbenchBuildsStillPublishBundledThenUpdatedNotes() = runBlocking {
        val updates = mutableListOf<String?>()
        loadAboutReleaseNotes(
            "top.wkbin.tianxuan", "0.41.0", { "Bundled" },
            { requested -> assertEquals("0.41.0", requested); "Remote" },
        ) { updates += it }
        assertEquals(listOf("Bundled", "Remote"), updates)
    }
}

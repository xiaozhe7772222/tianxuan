package top.wkbin.tianxuan.runtime

import java.io.File
import java.nio.file.Files
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

class WorkspaceProjectIndexTest {
    @get:Rule val tmp = TemporaryFolder()
    private fun discover(root: File, paths: Set<String> = emptySet(), names: Set<String> = emptySet()) =
        WorkspaceProjectIndex.discover(root, paths, names) { it.firstOrNull()?.isLetterOrDigit() == true }

    @Test fun recoversAliasAndLegacyLabelNotTheParent() {
        val root = tmp.newFolder()
        val nested = root.resolve("projects/alias").apply { mkdirs() }
        val legacy = root.resolve("repos/team/legacy").apply { mkdirs() }
        WorkspaceProjectIndex.write(nested, "demo", "FLUTTER", "LOCAL_ARCHIVE")
        legacy.resolve(WorkspaceProjectIndex.METADATA).writeText("type=ANDROID\nsource=TEMPLATE\n")
        assertEquals(mapOf("demo" to nested, "legacy" to legacy), discover(root))
        assertEquals("FLUTTER", WorkspaceProjectIndex.field(nested, "type"))
        assertEquals("ANDROID", WorkspaceProjectIndex.field(legacy, "type"))
    }

    @Test fun skipsRegisteredContainersSymlinksAndUnlinkedProjects() {
        val root = tmp.newFolder()
        val nested = root.resolve("projects/registered").apply { mkdirs() }
        val removed = root.resolve("removed").apply { mkdirs() }
        removed.resolve(WorkspaceArchive.UNLINKED).createNewFile()
        Files.createSymbolicLink(root.resolve("link").toPath(), tmp.newFolder().toPath())
        root.resolve("sdcard").mkdir()
        assertTrue(discover(root, setOf(nested.path)).isEmpty())
    }

    @Test fun recoversTopLevelWithoutReplacingExistingAlias() {
        val root = tmp.newFolder()
        val nested = root.resolve("repos/path").apply { mkdirs() }
        val top = root.resolve("local").apply { mkdirs() }
        WorkspaceProjectIndex.write(nested, "demo", "GENERAL", "GITHUB")
        assertEquals(mapOf("path" to nested, "local" to top), discover(root, names = setOf("demo")))
    }

    @Test fun probesBoundedTextAndRefusesLinkedMetadata() {
        val root = tmp.newFolder()
        val file = root.resolve("gradle").apply { writeText("1234".repeat(5000)) }
        assertEquals("1234", WorkspaceProjectIndex.probe(root, file, 4))
        val target = tmp.newFile().apply { writeText("type=FLUTTER") }
        Files.createSymbolicLink(root.resolve(WorkspaceProjectIndex.METADATA).toPath(), target.toPath())
        assertNull(WorkspaceProjectIndex.field(root, "type"))
        assertThrows(IllegalStateException::class.java) { WorkspaceProjectIndex.write(root, "demo", "GENERAL", "GITHUB") }
        assertEquals("type=FLUTTER", target.readText())
    }
}

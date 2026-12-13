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

    @Test fun skipsStagingAndUnlinkedDescendantsWithoutHidingOtherProjects() {
        val root = tmp.newFolder()
        root.resolve("broken/.tianxuan-import-staging").mkdirs()
        root.resolve("team/draft/.tianxuan-import-staging-42").mkdirs()
        val unlinked = root.resolve("team2/repo/old").apply { mkdirs() }
        WorkspaceProjectIndex.unlink(unlinked)
        val good = root.resolve("team/ready").apply { mkdirs() }
        WorkspaceProjectIndex.write(good, "ready", "GENERAL", "GITHUB")
        assertEquals(mapOf("ready" to good), discover(root))
    }

    @Test fun rollbackRemovesOnlyOwnedEmptyAncestors() {
        val root = tmp.newFolder()
        val existing = root.resolve("preexisting").apply { mkdir() }
        val created = mutableListOf<File>()
        WorkspaceProjectIndex.prepare(root, existing.resolve("team/source"), created)
        assertEquals(2, created.size)
        WorkspaceProjectIndex.rollbackEmptyDirectories(created)
        assertTrue(existing.isDirectory)
        assertTrue(existing.list()!!.isEmpty())
        created.clear()
        WorkspaceProjectIndex.prepare(root, root.resolve("team/import"), created)
        val other = root.resolve("team/concurrent").apply { writeText("keep") }
        WorkspaceProjectIndex.rollbackEmptyDirectories(created)
        assertEquals("keep", other.readText())
        assertEquals(listOf("concurrent"), other.parentFile!!.list()!!.toList())
    }

    @Test fun refusesExistingDestinationAndLinkedParentDuringPreparation() {
        val root = tmp.newFolder()
        val existing = root.resolve("existing").apply { mkdir() }
        val created = mutableListOf<File>()
        assertThrows(IllegalArgumentException::class.java) { WorkspaceProjectIndex.prepare(root, existing, created) }
        Files.createSymbolicLink(root.resolve("link").toPath(), tmp.newFolder().toPath())
        assertThrows(IllegalArgumentException::class.java) {
            WorkspaceProjectIndex.prepare(root, root.resolve("link/project"), created)
        }
        assertTrue(created.isEmpty())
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

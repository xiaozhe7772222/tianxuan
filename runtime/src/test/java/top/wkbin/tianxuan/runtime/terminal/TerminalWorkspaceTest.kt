package top.wkbin.tianxuan.runtime.terminal

import java.io.File
import java.nio.file.Files
import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import top.wkbin.tianxuan.core.database.WorkspaceEntity

class TerminalWorkspaceTest {
    @get:Rule val root = TemporaryFolder()
    private val home by lazy { root.newFolder("workspace").canonicalFile }
    private val shared by lazy { root.newFolder("shared").canonicalFile }
    private val resolver by lazy { TerminalWorkspace(home, shared) }
    private fun record(name: String, path: File) = WorkspaceEntity(name, path.absolutePath, 0L)

    @Test fun workspaceNameAndTabletChatPathFindTheSameNestedRegistration() {
        val actual = home.resolve("sub/user project").apply { mkdirs() }
        val rows = listOf(record("alias", actual))
        assertEquals("/workspace/sub/user project", resolver.resolve("alias", rows))
        assertEquals("/workspace/sub/user project", resolver.resolve("/workspace/sub/user project", rows))
        assertThrows(IllegalStateException::class.java) { resolver.resolve("/workspace/alias", rows) }
    }

    @Test fun sharedSpaceAndNamedSharedProjectKeepTheirGuestPaths() {
        val dir = shared.resolve("Download/甲").apply { mkdirs() }
        val rows = listOf(record("test", dir))
        assertEquals("/sdcard/Download/甲", resolver.resolve("test", rows))
        assertEquals("/sdcard/Download/甲", resolver.resolve("/sdcard/Download/甲", rows))
        assertEquals("/sdcard", resolver.resolve("/sdcard", rows))
    }

    @Test fun bareSdcardIsOnlyARegisteredProjectAndNeverTheSharedRoot() {
        val project = home.resolve("sdcard").apply { mkdirs() }
        val rows = listOf(record("sdcard", project))
        assertEquals("/workspace/sdcard", resolver.resolve("sdcard", rows))
        assertEquals("/sdcard", resolver.resolve("/sdcard", rows))
        assertThrows(IllegalStateException::class.java) { resolver.resolve("sdcard", emptyList()) }
        project.delete()
        assertThrows(IllegalStateException::class.java) { resolver.resolve("sdcard", rows) }
    }

    @Test fun deletedUnlinkedAndUnregisteredPathsDoNotBecomeRootOrAnotherProject() {
        val actual = home.resolve("present").apply { mkdirs() }
        val rows = listOf(record("gone", home.resolve("deleted")))
        for (query in listOf("gone", "/workspace/deleted", "/workspace/present", "missing", "/root")) {
            assertThrows(IllegalStateException::class.java) { resolver.resolve(query, rows) }
        }
        assertThrows(IllegalStateException::class.java) {
            resolver.resolve("/workspace/present", listOf(record("one", actual), record("two", actual)))
        }
    }

    @Test fun noTraversalOrWhitespaceOnlySegment() {
        val rows = listOf(record("demo", home.resolve("demo").apply { mkdirs() }))
        for (query in listOf("", "  ", "/workspace/../demo", "/workspace/demo/", "/workspace//demo",
            "/workspace/./demo", "/workspace/ /demo", "/workspace/demo\u0000")) {
            assertThrows(IllegalArgumentException::class.java) { resolver.resolve(query, rows) }
        }
    }

    @Test fun registeredDirectoryCannotEscapeThroughASiblingPrefixOrSymlinkSwap() {
        val unrelated = root.newFolder("workspace-copy")
        val alias = home.resolve("alias")
        Files.createSymbolicLink(alias.toPath(), unrelated.toPath())
        val rows = listOf(record("prefix", unrelated), record("alias", alias), record("base", home))
        for (query in listOf("prefix", "alias", "/workspace/alias", "base")) {
            assertThrows(IllegalStateException::class.java) { resolver.resolve(query, rows) }
        }
    }

    @Test fun exactSharedMountOrItsCoveringParentIsAccepted() {
        val cwd = "/sdcard/Download/app"
        resolver.verifySharedMount(cwd, arrayOf("proot", "-b", "$shared:/sdcard", "-w", cwd))
        resolver.verifySharedMount(cwd, arrayOf("proot", "-b", "$shared/Download:/sdcard/Download", "-w", cwd))
        resolver.verifySharedMount(cwd, arrayOf("proot", "-b", "$shared/Download/app:$cwd", "-w", cwd))
        resolver.verifySharedMount("/sdcard", arrayOf("proot", "-b", "$shared:/sdcard", "-w", "/sdcard"))
        resolver.verifySharedMount("/workspace/real", emptyArray())
    }

    @Test fun wrongDisabledAndOverlaidSharedMountsAreRejected() {
        val cwd = "/sdcard/Download/app"
        val invalid = listOf(
            arrayOf("proot", "-w", cwd),
            arrayOf("proot", "-b", "$shared/Downloads:/sdcard/Downloads", "-w", cwd),
            arrayOf("proot", "-b", "$shared/Other:/sdcard/Download", "-w", cwd),
            arrayOf("proot", "-b", "$shared:/sdcard", "-b", "$shared/Other:/sdcard/Download", "-w", cwd),
            arrayOf("proot", "-b", "$shared:/sdcard", "-w", "/root"),
            arrayOf("proot", "-w", cwd, "/bin/sh", "-b", "$shared:/sdcard"),
        )
        for (args in invalid) assertThrows(IllegalStateException::class.java) { resolver.verifySharedMount(cwd, args) }
    }
}

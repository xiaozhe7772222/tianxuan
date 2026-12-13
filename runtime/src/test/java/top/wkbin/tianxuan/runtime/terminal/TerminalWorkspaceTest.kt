package top.wkbin.tianxuan.runtime.terminal

import java.io.File
import java.nio.file.Files
import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import top.wkbin.tianxuan.core.database.WorkspaceEntity
import top.wkbin.tianxuan.runtime.EnvironmentResolver
import top.wkbin.tianxuan.runtime.WorkspaceArchive
import top.wkbin.tianxuan.runtime.proot.ProotCommandBuilder
import top.wkbin.tianxuan.runtime.shell.SessionConfig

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

    @Test fun nameAndPathBothRejectAmbiguousOrNoncanonicalRegistrations() {
        val dir = home.resolve("project").apply { mkdir() }
        val duplicate = listOf(record("a", dir), record("b", dir))
        assertThrows(IllegalStateException::class.java) { resolver.resolve("a", duplicate) }
        assertThrows(IllegalStateException::class.java) { resolver.resolve("/workspace/project", duplicate) }
        val malformed = listOf(record("a", dir).copy(path = "$home//project"))
        assertThrows(IllegalStateException::class.java) { resolver.resolve("a", malformed) }
    }

    @Test fun interruptedImportAndUnlinkAreNotTerminalProjectsEvenIfARecordSurvives() {
        val dir = home.resolve("pending").apply { mkdir() }
        val rows = listOf(record("pending", dir))
        for (name in listOf(".tianxuan-import-staging-old", WorkspaceArchive.UNLINKED)) {
            val marker = dir.resolve(name).apply { createNewFile() }
            assertThrows(IllegalStateException::class.java) { resolver.resolve("pending", rows) }
            assertThrows(IllegalStateException::class.java) { resolver.resolve("/workspace/pending", rows) }
            marker.delete()
        }
        assertEquals("/workspace/pending", resolver.resolve("pending", rows))
    }

    @Test fun verifiesPrivateWorkspaceAgainstActualInteractiveArguments() {
        val dir = home.resolve("组/one project's files").apply { mkdirs() }
        val cwd = resolver.resolve("chosen", listOf(record("chosen", dir)))
        val rootfs = root.newFolder("rootfs")
        val other = root.newFolder("wrong")
        for (native in listOf(true, false)) {
            fun argv(base: File, requested: String) = ProotCommandBuilder(EnvironmentResolver())
                .buildInteractive(
                    prootBinary = root.root.resolve("proot"), rootfsDir = rootfs, workspaceDir = base,
                    config = SessionConfig(workingDirectory = requested), nativePty = native,
                ).toTypedArray()
            resolver.verifyProjectMount(cwd, argv(home, cwd))
            assertThrows(IllegalStateException::class.java) { resolver.verifyProjectMount(cwd, argv(other, cwd)) }
            assertThrows(IllegalStateException::class.java) { resolver.verifyProjectMount(cwd, argv(home, "/root")) }
        }
    }

    @Test fun aDirectoryReplacedAfterSelectionIsRejectedAtTheLaunchBoundary() {
        val dir = home.resolve("selected").apply { mkdir() }
        val cwd = resolver.resolve("project", listOf(record("project", dir)))
        val argv = arrayOf("proot", "-b", "$home:/workspace", "-w", cwd)
        dir.delete()
        assertThrows(IllegalStateException::class.java) { resolver.verifyProjectMount(cwd, argv) }
        Files.createSymbolicLink(dir.toPath(), home.resolve("other").apply { mkdir() }.toPath())
        assertThrows(IllegalStateException::class.java) { resolver.verifyProjectMount(cwd, argv) }
    }

    @Test fun conflictingBindingsAreRejectedButSamePrefixSiblingsAreNotPartOfAProject() {
        val selected = home.resolve("app").apply { mkdir() }
        val other = home.resolve("app-copy").apply { mkdir() }
        selected.resolve("src").mkdir()
        val cwd = "/workspace/app"
        fun verify(second: String) = resolver.verifyProjectMount(
            cwd, arrayOf("proot", "-b", "$home:/workspace", "-b", second, "-w", cwd),
        )
        verify("$other:/workspace/apple")
        verify("$selected/src:$cwd/src")
        assertThrows(IllegalStateException::class.java) { verify("$other:$cwd") }
        assertThrows(IllegalStateException::class.java) { verify("$other:$cwd/src") }
        assertThrows(IllegalStateException::class.java) {
            resolver.verifyProjectMount(cwd, arrayOf("proot", "-w", cwd, "/bin/sh", "-b", "$home:/workspace"))
        }
    }

    @Test fun exactSharedMountOrItsCoveringParentIsAccepted() {
        shared.resolve("Download/app").mkdirs()
        val cwd = "/sdcard/Download/app"
        resolver.verifyProjectMount(cwd, arrayOf("proot", "-b", "$shared:/sdcard", "-w", cwd))
        resolver.verifyProjectMount(cwd, arrayOf("proot", "-b", "$shared/Download:/sdcard/Download", "-w", cwd))
        resolver.verifyProjectMount(cwd, arrayOf("proot", "-b", "$shared/Download/app:$cwd", "-w", cwd))
        resolver.verifyProjectMount("/sdcard", arrayOf("proot", "-b", "$shared:/sdcard", "-w", "/sdcard"))
        resolver.verifyProjectMount("/root", emptyArray())
    }

    @Test fun wrongDisabledAndOverlaidSharedMountsAreRejected() {
        shared.resolve("Download/app").mkdirs()
        val cwd = "/sdcard/Download/app"
        val invalid = listOf(
            arrayOf("proot", "-w", cwd),
            arrayOf("proot", "-b", "$shared/Downloads:/sdcard/Downloads", "-w", cwd),
            arrayOf("proot", "-b", "$shared/Other:/sdcard/Download", "-w", cwd),
            arrayOf("proot", "-b", "$shared:/sdcard", "-b", "$shared/Other:/sdcard/Download", "-w", cwd),
            arrayOf("proot", "-b", "$shared:/sdcard", "-b", "$shared/Other:/sdcard/Download!", "-w", cwd),
            arrayOf("proot", "-b", "$shared:/sdcard", "-w", "/root"),
            arrayOf("proot", "-w", cwd, "/bin/sh", "-b", "$shared:/sdcard"),
        )
        for (args in invalid) assertThrows(IllegalStateException::class.java) { resolver.verifyProjectMount(cwd, args) }
    }
}

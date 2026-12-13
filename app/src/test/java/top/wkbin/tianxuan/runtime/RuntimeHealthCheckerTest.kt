package top.wkbin.tianxuan.runtime

import android.app.Application
import android.content.ContextWrapper
import android.content.pm.ApplicationInfo
import java.io.File
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import top.wkbin.tianxuan.core.common.logging.AppLogger
import top.wkbin.tianxuan.runtime.proot.ProotCommandBuilder
import top.wkbin.tianxuan.runtime.rootfs.RootfsValidator
import top.wkbin.tianxuan.runtime.shell.CommandResult
import top.wkbin.tianxuan.runtime.shell.ShellExecutor

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35], application = Application::class, manifest = Config.NONE)
class RuntimeHealthCheckerTest {
    @get:Rule val temporaryFolder = TemporaryFolder()

    @Test
    fun probeUsesRequestedRootAndNeverFallsBackToAnotherInstallation() = runBlocking {
        val native = temporaryFolder.newFolder("native")
        val context = object : ContextWrapper(null) {
            override fun getFilesDir(): File = temporaryFolder.root
            override fun getApplicationInfo() = ApplicationInfo().apply { nativeLibraryDir = native.absolutePath }
        }
        val paths = RuntimePathManager(context, RootfsValidator(ElfInspector()))
        paths.ensureDirectories()
        paths.bundledProotFile.writeBytes(ByteArray(4097))
        paths.bundledProotLoaderFile.writeBytes(ByteArray(4097))
        for (id in listOf("ubuntu", "alpine")) {
            val root = paths.rootfsDir(id)
            listOf("etc", "bin", "lib").forEach { File(root, it).mkdirs() }
            File(root, "etc/os-release").writeText("ID=$id")
            ElfInspectorTest.writeElf(File(root, "bin/sh"), interpreter = "/lib/loader")
            ElfInspectorTest.writeElf(File(root, "lib/loader"))
            paths.metadataDir(id).mkdirs()
            paths.rootfsInstalledMarker(id).writeText("installed")
        }

        // Capture arguments only; no process or guest file is executed.
        val probed = mutableListOf<String>()
        val stores = mutableListOf<String?>()
        val fake = object : ShellExecutor {
            override suspend fun execute(
                command: List<String>, workingDirectory: File?, environment: Map<String, String>,
                timeoutMs: Long, onOutput: ((String) -> Unit)?,
            ): CommandResult {
                probed.add(command[command.indexOf("-r") + 1])
                stores.add(environment["PROOT_L2S_DIR"])
                val output = "ID=example__TIANXUAN_HEALTH_SPLIT__aarch64__TIANXUAN_HEALTH_SPLIT__"
                return CommandResult(if (probed.size == 1) 0 else 1, output, "", 1)
            }
        }
        val builder = ProotCommandBuilder(EnvironmentResolver(), AppLogger(context) { it })
        val checker = RuntimeHealthChecker(paths, builder, fake)
        val selected = paths.listInstalledDistroIds().last()
        File(paths.workspaceDir, ".tianxuan-health").writeText("tianxuan-health-ok")
        val first = checker.check(selected.uppercase())
        assertTrue(first.detail, first.isHealthy)
        assertFalse(checker.check("missing").isHealthy)
        // A failed probe must not be accepted on the strength of a previous workspace marker.
        assertFalse(checker.check(selected).isHealthy)
        assertEquals(List(2) { paths.rootfsDir(selected).absolutePath }, probed)
        assertEquals(List(2) { File(paths.rootfsDir(selected), ".l2s").absolutePath }, stores)
        assertFalse(File(paths.rootfsDir(paths.listInstalledDistroIds().first()), ".l2s").exists())
        assertTrue(paths.rootfsInstalledMarker(selected).delete())
        assertFalse(checker.check(selected).isHealthy)
        assertEquals(2, probed.size)
    }
}

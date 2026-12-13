package top.wkbin.tianxuan.runtime

import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import top.wkbin.tianxuan.runtime.build.WorkspaceBuildInvocation

class WorkspaceBuildInvocationTest {
    @Test fun qemuRetryKeepsTheSameArgumentsForAllManagedVariants() {
        val managed = "/opt/tianxuan/scripts/tianxuan-build.sh"
        listOf(false, true).forEach { flutter ->
            listOf(false, true).forEach { release ->
                val build = WorkspaceBuildInvocation(flutter, release)
                val target = if (flutter) {
                    if (release) "apk --release --target-platform android-arm64" else "apk --debug --target-platform android-arm64"
                } else if (release) "assembleRelease" else "assembleDebug"
                val kind = if (flutter) "flutter" else "android"
                val expected = "/bin/sh '$managed' $kind '/workspace/demo' $target"
                assertEquals(expected, build.command(managed, "/workspace/demo", false))
                assertEquals("$expected --qemu", build.command(managed, "/workspace/demo", true))
            }
        }
    }

    @Test fun customScriptsReceiveOneTargetAndLiteralProjectPath() {
        val build = WorkspaceBuildInvocation(flutter = true, release = true)
        val target = "apk --release --target-platform android-arm64"
        val command = build.command("/tmp/my script.sh", "/workspace/d'今天 \$HOME", qemu = true)
        assertEquals("/bin/sh '/tmp/my script.sh' '/workspace/d'\\''今天 \$HOME' '$target' --qemu", command)
    }

    @Test fun qemuFlutterEntryForwardsAndHonorsTheRequestedTarget() {
        val scripts = File("../app/src/main/assets/scripts")
        val engine = scripts.resolve("tianxuan-build.sh").readText()
        val qemu = scripts.resolve("build_flutter_qemu.sh").readText()
        assertEquals(4, engine.lineSequence().count { it.trim().startsWith("verify_build_outputs ") })
        assertFalse(engine.contains("-exec ls -t"))
        assertTrue(engine.contains("build_flutter_qemu.sh \"\$project\" \"\$target\""))
        assertTrue(qemu.contains("mode=--release"))
        assertTrue(qemu.contains("mode=--debug"))
        assertEquals(2, qemu.lineSequence().count { it.contains("build apk \"\$mode\" --target-platform android-arm64") })
        assertFalse(qemu.contains("build apk --debug"))
    }

    @Test fun offlinePubResolutionIsNotRepeatedByFlutterBuild() {
        val scripts = File("../app/src/main/assets/scripts")
        for (script in listOf("build_flutter.sh", "build_flutter_qemu.sh")) {
            val lines = scripts.resolve(script).readLines().map(String::trim).filterNot { it.startsWith("#") }
            val pub = lines.indexOfFirst { it.endsWith("pub get --offline --verbose") }
            val builds = lines.filter { it.contains(" build ") && it.endsWith("--verbose") }
            assertTrue(pub >= 0)
            assertEquals(2, builds.size)
            assertTrue(builds.none { it.contains("--offline") })
            assertTrue(builds.single { it.contains("--no-pub") }.let { lines.indexOf(it) > pub })
            assertTrue(builds.any { !it.contains("--no-pub") })
        }
    }
}

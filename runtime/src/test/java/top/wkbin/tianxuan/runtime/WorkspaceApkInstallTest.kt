package top.wkbin.tianxuan.runtime

import java.io.File
import java.io.IOException
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.cancel
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertSame
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test
import top.wkbin.tianxuan.runtime.build.WorkspaceInstallOutcome
import top.wkbin.tianxuan.runtime.build.installWorkspaceApk

class WorkspaceApkInstallTest {
    private val apk = File("example-debug.apk")

    @Test fun directSuccessDoesNotRequestAnotherInstall() = runBlocking {
        val status = installWorkspaceApk(apk, {
            assertEquals(apk, it)
            Result.success("安装成功")
        }) { _, _ -> error("不应重复安装") }
        assertEquals(WorkspaceInstallOutcome.INSTALLED, status)
    }

    @Test fun disconnectedAdbResultRequestsConfirmationOnceWithoutClaimingSuccess() = runBlocking {
        var prompts = 0
        val status = installWorkspaceApk(apk, { Result.failure(IllegalStateException("ADB 未连接")) }) { file, check ->
            check()
            assertEquals(apk, file)
            prompts++
            true
        }
        assertEquals(1, prompts)
        assertEquals(WorkspaceInstallOutcome.AWAITING_CONFIRMATION, status)
        assertFalse(status.notice(apk.name).contains("已安装"))
        assertTrue(status.notice(apk.name).contains("确认"))
    }

    @Test fun thrownAdbErrorAndUnavailableInstallerStillExposeExportedFile() = runBlocking {
        val status = installWorkspaceApk(apk, { throw IOException("连接中断") }) { _, _ -> false }
        assertEquals(WorkspaceInstallOutcome.EXPORTED_ONLY, status)
        assertTrue(status.notice(apk.name).contains("Download/${apk.name}"))
        assertTrue(status.notice(apk.name).contains("尚未安装"))
    }

    @Test fun thrownOrWrappedCancellationNeverOpensInstaller() {
        for (wrapped in listOf(true, false)) {
            val cancelled = CancellationException("用户取消")
            val cause = assertThrows(CancellationException::class.java) {
                runBlocking {
                    installWorkspaceApk(apk, {
                        if (wrapped) Result.failure(cancelled) else throw cancelled
                    }) { _, _ -> error("取消后不可调起系统安装器") }
                }
            }
            assertSame(cancelled, cause)
        }
    }

    @Test fun alreadyCancelledBuildCannotStartAdb() = runBlocking {
        var attempted = false
        val job = launch {
            cancel()
            installWorkspaceApk(apk, {
                attempted = true
                Result.success("安装成功")
            }) { _, _ -> error("取消后不可回退") }
        }
        job.join()
        assertTrue(job.isCancelled)
        assertFalse(attempted)
    }

    @Test fun cancellationWhileAdbIsReturningFailureStopsFallback() = runBlocking {
        var prompted = false
        val job = launch {
            installWorkspaceApk(apk, {
                currentCoroutineContext().cancel()
                Result.failure(IOException("连接关闭"))
            }) { _, _ ->
                prompted = true
                true
            }
        }
        job.join()
        assertTrue(job.isCancelled)
        assertFalse(prompted)
    }

    @Test fun cancellationDuringStagingIsCheckedBeforeTheAndroidIntent() = runBlocking {
        var staged = false
        var started = false
        val job = launch {
            installWorkspaceApk(apk, { Result.failure(IOException("ADB 未连接")) }) { _, checkActive ->
                staged = true
                cancel()
                checkActive()
                started = true
                true
            }
        }
        job.join()
        assertTrue(staged)
        assertTrue(job.isCancelled)
        assertFalse(started)
    }
}

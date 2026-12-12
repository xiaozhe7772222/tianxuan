package top.wkbin.tianxuan.runtime.build

import java.io.File
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive

/** APK 导出成功不等于已安装；系统安装器返回的只是确认界面已打开。 */
internal enum class WorkspaceInstallOutcome(val step: String) {
    INSTALLED("APK 已安装"),
    AWAITING_CONFIRMATION("等待确认安装"),
    EXPORTED_ONLY("APK 已导出"),
    ;

    fun notice(fileName: String): String = when (this) {
        INSTALLED -> "已通过内置 ADB 安装到设备。"
        AWAITING_CONFIRMATION -> "系统安装器已打开，请在弹窗中确认安装。"
        EXPORTED_ONLY -> "尚未安装，APK 已导出至 Download/$fileName，可手动安装。"
    }
}

/** 保留原有的 ADB → 系统确认路径。中止构建不是安装失败，不可触发下一种安装方式。 */
internal suspend fun installWorkspaceApk(
    apk: File,
    installDirect: suspend (File) -> Result<String>,
    requestInstall: (File, checkActive: () -> Unit) -> Boolean,
): WorkspaceInstallOutcome {
    val context = currentCoroutineContext()
    context.ensureActive()
    val installed = try {
        // installApk 本身返回 Result；检查外层 runCatching 会把内层失败当成成功。
        installDirect(apk).getOrThrow()
        true
    } catch (cancelled: CancellationException) {
        throw cancelled
    } catch (_: Exception) {
        false
    }
    context.ensureActive()
    if (installed) return WorkspaceInstallOutcome.INSTALLED

    // 准备大 APK 的临时副本可能耗时，启动系统 Activity 前再检查一次。
    val opened = requestInstall(apk) { context.ensureActive() }
    context.ensureActive()
    return if (opened) WorkspaceInstallOutcome.AWAITING_CONFIRMATION else WorkspaceInstallOutcome.EXPORTED_ONLY
}

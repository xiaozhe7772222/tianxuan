package top.wkbin.tianxuan.runtime

import top.wkbin.tianxuan.runtime.proot.ProotCommandBuilder
import top.wkbin.tianxuan.runtime.shell.ShellCommand
import top.wkbin.tianxuan.runtime.shell.ShellExecutor
import java.io.File

class RuntimeHealthChecker(
    private val pathManager: RuntimePathManager,
    private val prootCommandBuilder: ProotCommandBuilder,
    private val shellExecutor: ShellExecutor,
) {
    suspend fun check(distroId: String): RuntimeHealth {
        if (!pathManager.isProotInstalled()) {
            return RuntimeHealth(
                status = RuntimeHealthStatus.UNHEALTHY,
                detail = "PRoot 运行组件不完整：缺少或无法读取 APK 内的 ARM64 tracee loader",
            )
        }
        val id = distroId.trim().lowercase()
        if (!id.matches(Regex("[a-z0-9][a-z0-9_-]{0,31}")) || !pathManager.isDistroInstalled(id)) {
            return RuntimeHealth(
                status = RuntimeHealthStatus.UNHEALTHY,
                detail = "所选发行版未安装或 RootFS 校验失败，请检查 sh 和 ARM64 动态加载器。",
            )
        }

        val healthMarker = ".tianxuan-health"
        // 三条 PRoot 命令合并为单次探针：每次冷启动都要完整拉起 proot 进程，
        // 串行 3 次是启动路径上的主要延迟之一。拆分符保证输出仍可精确归位。
        val probeSplit = "__TIANXUAN_HEALTH_SPLIT__"
        val probeResult = runCatching {
            runCommand(
                pathManager.rootfsDir(id),
                ShellCommand(
                    "cat /etc/os-release; echo $probeSplit; uname -m; echo $probeSplit; " +
                        "mkdir -p /workspace && echo tianxuan-health-ok > /workspace/$healthMarker",
                ),
            )
        }.getOrElse {
            if (it is kotlinx.coroutines.CancellationException) throw it
            failedCommandResult(it)
        }
        val probeParts = probeResult.stdout.split(probeSplit)
        val osRelease = probeParts.getOrNull(0)?.trim().orEmpty()
        val architecture = probeParts.getOrNull(1)?.trim().orEmpty()
        val workspaceFile = File(pathManager.workspaceDir, healthMarker)
        val workspaceWritable = workspaceFile.isFile &&
            workspaceFile.readText().contains("tianxuan-health-ok")

        val healthy = probeResult.isSuccess && osRelease.isNotBlank() &&
            architecture.isNotBlank() &&
            workspaceWritable

        return RuntimeHealth(
            status = if (healthy) RuntimeHealthStatus.HEALTHY else RuntimeHealthStatus.UNHEALTHY,
            osRelease = osRelease.ifBlank { null },
            architecture = architecture.ifBlank { null },
            workspaceWritable = workspaceWritable,
            detail = if (healthy) null else buildFailureDetail(probeResult, workspaceWritable),
        )
    }

    private fun buildFailureDetail(
        probe: top.wkbin.tianxuan.runtime.shell.CommandResult,
        workspaceWritable: Boolean,
    ): String {
        val details = buildList {
            if (probe.isBlankOrFailed()) add(probe.describeFailure("health-probe"))
            if (!workspaceWritable) add("workspace marker missing or unreadable")
        }
        return details.ifEmpty { listOf("Health probe returned empty output") }.joinToString("; ")
    }

    private fun top.wkbin.tianxuan.runtime.shell.CommandResult.isBlankOrFailed(): Boolean =
        !isSuccess || stdout.isBlank()

    private fun top.wkbin.tianxuan.runtime.shell.CommandResult.describeFailure(
        label: String,
    ): String {
        val output = (stderr.ifBlank { stdout }).trim().replace(Regex("\\s+"), " ")
        if (output.contains("execve(") && output.contains("No such file or directory")) {
            return "$label exit=$exitCode: PRoot tracee loader 或 Guest ELF 解释器未能启动"
        }
        if (output.contains("the loader was not found", ignoreCase = true)) {
            return "$label exit=$exitCode: PRoot 外置 loader 缺失或不可执行"
        }
        val detail = output.take(240).ifBlank { "no diagnostic output" }
        return "$label exit=$exitCode: $detail"
    }

    private suspend fun runCommand(rootfs: File, command: ShellCommand) = shellExecutor.execute(
        command = prootCommandBuilder.build(
            prootBinary = pathManager.activeProotFile(),
            rootfsDir = rootfs,
            workspaceDir = pathManager.workspaceDir,
            tmpDir = pathManager.tmpDir,
            attachmentsDir = pathManager.attachmentsDir,
            command = command,
        ),
        environment = pathManager.hostProcessEnvironment(rootfsOverride = rootfs),
        timeoutMs = command.timeoutMs,
    )

    private fun failedCommandResult(throwable: Throwable) =
        top.wkbin.tianxuan.runtime.shell.CommandResult(
            exitCode = 126,
            stdout = "",
            stderr = throwable.message ?: throwable.javaClass.simpleName,
            durationMs = 0L,
        )
}

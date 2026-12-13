package top.wkbin.tianxuan.runtime.proot

import top.wkbin.tianxuan.core.model.StorageMountBinding
import top.wkbin.tianxuan.runtime.shell.SessionConfig
import top.wkbin.tianxuan.runtime.shell.ShellCommand
import java.io.File
import java.util.Base64

/**
 * ROOT 模式下的 chroot 命令构建器。
 *
 * 关键安全边界：所有 mount 与 chroot 都在 **独立的 mount namespace** 内执行
 * （unshare -m），namespace 随进程退出被内核回收，不会把 bind mount 残留到
 * 全机 namespace，也不会污染宿主视图。
 *
 * 脚本通过 base64 传入 unshare 的 stdin，避免多层 shell 引号转义出错。
 */
class ChrootCommandBuilder {

    fun build(
        rootfsDir: File,
        command: ShellCommand,
        workspaceDir: File,
        homeDir: File = File(rootfsDir.parentFile, "home"),
        optDir: File = File(rootfsDir.parentFile, "opt/tianxuan"),
        tmpDir: File = File(rootfsDir.parentFile, "tmp"),
        attachmentsDir: File = File(rootfsDir.parentFile, "attachments"),
        mounts: List<StorageMountBinding> = emptyList(),
    ): List<String> {
        val inner = buildString {
            appendMountNamespace(rootfsDir, workspaceDir, homeDir, optDir, tmpDir, attachmentsDir, mounts)
            append("exec chroot '").append(shellQuote(rootfsDir.absolutePath)).append("' /usr/bin/env -i ")
            append("HOME=/root ")
            append("PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin ")
            append("TERM=xterm-256color LANG=C.UTF-8 ")
            append("/bin/bash -lc '").append(shellQuote(command.commandLine)).append("'\n")
        }
        return listOf("su", "-c", wrapInPrivateNamespace(inner))
    }

    fun buildInteractive(
        rootfsDir: File,
        config: SessionConfig,
        workspaceDir: File,
        homeDir: File = File(rootfsDir.parentFile, "home"),
        optDir: File = File(rootfsDir.parentFile, "opt/tianxuan"),
        tmpDir: File = File(rootfsDir.parentFile, "tmp"),
        attachmentsDir: File = File(rootfsDir.parentFile, "attachments"),
        mounts: List<StorageMountBinding> = emptyList(),
    ): List<String> {
        val columns = config.columns.coerceIn(20, 400)
        val rows = config.rows.coerceIn(5, 200)
        val inner = buildString {
            appendMountNamespace(rootfsDir, workspaceDir, homeDir, optDir, tmpDir, attachmentsDir, mounts)
            append("exec chroot '").append(shellQuote(rootfsDir.absolutePath)).append("' /usr/bin/env -i ")
            append("HOME=/root ")
            append("PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin ")
            append("TERM=xterm-256color LANG=C.UTF-8 COLUMNS=").append(columns).append(" LINES=").append(rows).append(" ")
            append("/bin/bash -lc '").append(shellQuote(config.commandLine)).append("'\n")
        }
        return listOf("su", "-c", wrapInPrivateNamespace(inner))
    }

    /** 在独立 mount namespace 内准备挂载点，然后由调用方 chroot 执行。 */
    private fun StringBuilder.appendMountNamespace(
        rootfsDir: File,
        workspaceDir: File,
        homeDir: File,
        optDir: File,
        tmpDir: File,
        attachmentsDir: File,
        mounts: List<StorageMountBinding>,
    ) {
        val rootfs = shellQuote(rootfsDir.absolutePath)
        append("set -e\n")
        append("BB=''\n")
        append("for C in /data/adb/ksu/bin/busybox /data/adb/magisk/busybox /data/adb/ap/bin/busybox; do\n")
        append("  if [ -x \"\$C\" ]; then BB=\"\$C\"; break; fi\n")
        append("done\n")
        append("[ -n \"\$BB\" ] || { echo 'root busybox not found' >&2; exit 127; }\n")
        append("\$BB mount --make-rprivate / || true\n")
        append("\$BB mount -t proc proc '").append(rootfs).append("/proc'\n")
        append("\$BB mount --bind /dev '").append(rootfs).append("/dev'\n")
        append("\$BB mount -t sysfs sysfs '").append(rootfs).append("/sys'\n")
        append("\$BB mount -t devpts devpts '").append(rootfs).append("/dev/pts'\n")
        append("\$BB mount --bind '").append(shellQuote(tmpDir.absolutePath)).append("' '").append(rootfs).append("/tmp'\n")
        append("\$BB mount --bind '").append(shellQuote(workspaceDir.absolutePath)).append("' '").append(rootfs).append("/workspace'\n")
        append("\$BB mount --bind '").append(shellQuote(homeDir.absolutePath)).append("' '").append(rootfs).append("/root'\n")
        append("\$BB mount --bind '").append(shellQuote(optDir.absolutePath)).append("' '").append(rootfs).append("/opt/tianxuan'\n")
        attachmentsDir.mkdirs()
        append("\$BB mount --bind '").append(shellQuote(attachmentsDir.absolutePath)).append("' '").append(rootfs).append("/attachments'\n")
        mounts.forEach { binding ->
            if (StorageMountBinding.validationError(binding) != null) return@forEach
            append("\$BB mount --bind '").append(shellQuote(binding.hostPath)).append("' '")
            append(rootfs).append(shellQuote(binding.guestPath)).append("'\n")
        }
    }

    private fun wrapInPrivateNamespace(inner: String): String {
        val encoded = Base64.getEncoder().encodeToString(inner.toByteArray(Charsets.UTF_8))
        return "echo '$encoded' | base64 -d | unshare -m /system/bin/sh"
    }

    private fun shellQuote(value: String): String = value.replace("'", "'\\''")
}

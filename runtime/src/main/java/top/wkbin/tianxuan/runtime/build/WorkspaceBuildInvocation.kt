package top.wkbin.tianxuan.runtime.build

/** Keep the requested target across native builds, direct QEMU builds and retry paths. */
internal class WorkspaceBuildInvocation(private val flutter: Boolean, release: Boolean) {
    private val mode = if (release) "release" else "debug"
    val target = if (flutter) "apk --$mode --target-platform android-arm64"
        else if (release) "assembleRelease" else "assembleDebug"

    /** Managed scripts take separate arguments; custom scripts retain their single target argument. */
    fun command(script: String, project: String, qemu: Boolean): String {
        fun quote(arg: String) = "'" + arg.replace("'", "'\\''") + "'"
        val managed = script.substringAfterLast('/') == "tianxuan-build.sh"
        val args = mutableListOf("/bin/sh", quote(script))
        if (managed) args += if (flutter) "flutter" else "android"
        args += quote(project)
        args += if (managed) target else quote(target)
        if (qemu) args += "--qemu"
        return args.joinToString(" ")
    }
}

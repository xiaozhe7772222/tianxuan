package top.wkbin.tianxuan.runtime.terminal

import com.termux.terminal.TerminalSession
import kotlinx.coroutines.delay
import kotlinx.coroutines.withTimeoutOrNull
import top.wkbin.tianxuan.runtime.shell.InteractiveLaunchSpec

/** Local-only ownership boundary, informed by TaiXu v1.18.0's TerminalProcess. */
internal interface TerminalProcess {
    val session: TerminalSession
    val isAlive: Boolean
    suspend fun finish()
    fun write(data: ByteArray)
}

internal class LocalTerminalProcess(
    launch: InteractiveLaunchSpec,
    client: TerminalSessionClientRouter,
) : TerminalProcess {
    override val session = TerminalSession(
        launch.executable, launch.workingDirectory, launch.arguments, launch.environment, 2000, client,
    )
    override val isAlive get() = session.isRunning

    override suspend fun finish() {
        // Termux 0.118 reports pid=0 as running until the first layout creates the actual PTY.
        // finishIfRunning() must never call Os.kill(0, ...) for an unmounted session.
        if (session.pid <= 0) return
        session.finishIfRunning()
        check(withTimeoutOrNull(5_000) {
            while (session.isRunning) delay(20)
            true
        } == true) { "终端进程尚未退出，请重试" }
    }

    override fun write(data: ByteArray) {
        if (session.pid > 0 && data.isNotEmpty()) session.write(data, 0, data.size)
    }
}

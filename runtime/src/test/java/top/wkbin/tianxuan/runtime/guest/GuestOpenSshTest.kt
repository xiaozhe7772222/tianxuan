package top.wkbin.tianxuan.runtime.guest

import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Test
import java.io.File
import java.net.InetAddress
import java.net.ServerSocket
import java.nio.file.Files
import java.util.UUID
import java.util.concurrent.TimeUnit

/**
 * Opt-in Linux integration fixture. No network beyond loopback and no existing SSH configuration,
 * user keys, elevated privileges, container or app data. Do not run as root.
 */
class GuestOpenSshTest {
    @Test(timeout = 35_000L)
    fun newManualPtyStartsInOriginalProjectAndRejectsWrongPinOrDirectory() {
        val mode = System.getenv("TX_TEST_LOCAL_GUEST")
        assumeTrue(mode == "1" || mode == "auth")
        val uid = command("id", "-u").toInt()
        check(uid in 1000..60000)
        val user = command("id", "-un")
        val base = Files.createTempDirectory("guest-check-").toFile().canonicalFile
        try {
            val project = base.resolve("项目 Demo").apply { mkdir() }
            val marker = UUID.randomUUID().toString()
            project.resolve("fixture-marker").writeText(marker)
            val serverKey = base.resolve("host").path
            command("ssh-keygen", "-q", "-t", "ecdsa", "-b", "256", "-N", "", "-f", serverKey)
            val fingerprint = command("ssh-keygen", "-lf", "$serverKey.pub", "-E", "sha256").split(' ')[1]
            val allowed = base.resolve("authorized_keys")
            val port = ServerSocket(0, 1, InetAddress.getByName("127.0.0.1")).use { it.localPort }
            val config = base.resolve("config").apply {
                writeText(
                    """
                    ListenAddress 127.0.0.1
                    Port $port
                    HostKey $serverKey
                    PidFile ${base.path}/pid
                    AuthorizedKeysFile ${allowed.path}
                    PermitRootLogin no
                    AllowUsers $user
                    AuthenticationMethods publickey
                    PasswordAuthentication no
                    KbdInteractiveAuthentication no
                    PermitUserRC no
                    DisableForwarding yes
                    PermitTTY yes
                    LoginGraceTime 10
                    UsePAM no
                    LogLevel ERROR
                    """.trimIndent() + "\n",
                )
            }
            val server = ProcessBuilder("/usr/sbin/sshd", "-D", "-e", "-f", config.path)
                .redirectErrorStream(true).redirectOutput(base.resolve("server.log")).start()
            try {
                repeat(60) {
                    if (!base.resolve("pid").exists() && server.isAlive) Thread.sleep(30)
                }
                check(server.isAlive && base.resolve("pid").isFile) { "Loopback fixture failed to start" }
                val target = GuestTarget(user, port, fingerprint, project.path)
                GuestLogin.generate().use { login ->
                    allowed.writeText(login.authorizedKey + "\n")
                    val wrong = GuestTarget(user, port, "SHA256:" + "A".repeat(43), project.path)
                    assertEquals(GuestFailure.PIN, assertThrows(GuestException::class.java) { login.connect(wrong) }.reason)
                    assertEquals(GuestFailure.CLOSED, assertThrows(GuestException::class.java) { login.connect(target) }.reason)
                }
                GuestLogin.generate().use { login ->
                    assertEquals(GuestFailure.AUTH, assertThrows(GuestException::class.java) { login.connect(target) }.reason)
                }
                GuestLogin.generate().use { login ->
                    allowed.writeText(login.authorizedKey + "\n")
                    if (mode == "auth") {
                        // Restricted test hosts can authenticate but cannot chown the newly
                        // allocated PTY to the host tty group. Never elevate to work around it.
                        assertEquals(GuestFailure.CHECK, assertThrows(GuestException::class.java) { login.connect(target) }.reason)
                        assertTrue(base.resolve("server.log").readText().contains("chown(/dev/pts/"))
                        return
                    }
                    val absent = GuestTarget(user, port, fingerprint, "${project.path}/absent")
                    assertEquals(GuestFailure.PROJECT, assertThrows(GuestException::class.java) { login.connect(absent) }.reason)
                }
                GuestLogin.generate().use { login ->
                    allowed.writeText(login.authorizedKey + "\n")
                    login.connect(target).use { terminal ->
                        assertEquals(uid, terminal.uid)
                        terminal.resize(96, 31)
                        terminal.write(
                            ("pwd -P; stty size; cat fixture-marker; echo; grep NoNewPrivs /proc/self/status; " +
                                "printf fixture-only > fixture-write; exit\r").toByteArray(),
                        )
                        val output = java.io.ByteArrayOutputStream()
                        val bytes = ByteArray(1024)
                        while (output.size() <= 8192) {
                            val count = terminal.read(bytes)
                            if (count < 0) break
                            output.write(bytes, 0, count)
                        }
                        val transcript = output.toString("UTF-8")
                        assertTrue(transcript.contains(project.path))
                        assertTrue(transcript.contains("31 96"))
                        assertTrue(transcript.contains(marker))
                        assertTrue(transcript.contains("NoNewPrivs:\t1"))
                        assertEquals("fixture-only", project.resolve("fixture-write").readText())
                    }
                }
                check(server.isAlive) { "Closing the client must leave the service running" }
            } finally {
                server.destroy()
                if (!server.waitFor(2, TimeUnit.SECONDS)) server.destroyForcibly()
            }
        } finally {
            base.deleteRecursively()
        }
    }

    private fun command(vararg args: String): String {
        val command = ProcessBuilder(*args).start()
        check(command.waitFor(4, TimeUnit.SECONDS) && command.exitValue() == 0)
        return command.inputStream.bufferedReader().readText().trim()
    }
}

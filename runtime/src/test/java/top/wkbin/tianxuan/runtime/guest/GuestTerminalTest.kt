package top.wkbin.tianxuan.runtime.guest

import com.jcraft.jsch.HostKeyRepository
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertTrue
import org.junit.Assert.assertThrows
import org.junit.Test
import java.security.MessageDigest
import java.time.Instant
import java.util.Base64

class GuestTerminalTest {
    private val host = "test public key".toByteArray()
    private val pin = "SHA256:" + Base64.getEncoder().withoutPadding()
        .encodeToString(MessageDigest.getInstance("SHA-256").digest(host))
    private fun target(
        user: String = "dev",
        port: Int = 22022,
        fingerprint: String = pin,
        project: String = "/home/dev/原项目 App",
    ) = GuestTarget(user, port, fingerprint, project)

    @Test fun refusesPrivilegedNamesInvalidPortsAndUntrustedPaths() {
        listOf("root", "Root", "0", "", "user@host", "x'y", "-r").forEach {
            assertEquals(GuestFailure.USER, assertThrows(GuestException::class.java) { target(user = it) }.reason)
        }
        listOf(-1, 0, 22, 1023, 65536).forEach {
            assertEquals(GuestFailure.PORT, assertThrows(GuestException::class.java) { target(port = it) }.reason)
        }
        listOf("/", "demo", "/foo/", "/a//x", "/a/../x", "/a/.", "/x\n", "/b;z", "/x'h", "/a/$(pwd)", "/a:" +
            "b", "/a/" + "天".repeat(200)).forEach {
            assertEquals(GuestFailure.PROJECT, assertThrows(GuestException::class.java) { target(project = it) }.reason)
        }
        listOf("", "abc", "MD5:" + "a".repeat(43), pin + "=", "SHA256:" + "a".repeat(43)).forEach {
            assertEquals(GuestFailure.FINGERPRINT, assertThrows(GuestException::class.java) { target(fingerprint = it) }.reason)
        }
    }

    @Test fun pinIsBoundToExactAuthorityAndKeyWithNoTrustOnFirstUse() {
        val store = PinnedHost(target())
        assertEquals(HostKeyRepository.CHANGED, store.check("localhost", host))
        assertEquals(HostKeyRepository.CHANGED, store.check("[127.0.0.1]:22023", host))
        assertEquals(HostKeyRepository.CHANGED, store.check("[127.0.0.1]:22022", byteArrayOf(42)))
        assertEquals(HostKeyRepository.OK, store.check("[127.0.0.1]:22022", host))
        assertTrue(store.hostKey.isEmpty())
    }

    @Test fun noInteractiveBytesUntilFreshUidAndExactProjectMatch() {
        val expected = target()
        val pty = GuestHandshake(expected)
        val prefix = "${pty.challenge}:READY:"
        val bytes = ("${prefix}1000:${expected.project}\r\n$ ").byteInputStream()
        assertEquals(1000, pty.verify(bytes))
        assertEquals('$'.code, bytes.read())
        listOf(
            "${prefix}0:${expected.project}", "${prefix}999:${expected.project}", "${prefix}65534:${expected.project}",
            "${prefix}+1000:${expected.project}", "${prefix}1000:/home/dev", "shell", "x".repeat(1024),
            "${GuestHandshake(expected).challenge}:READY:1000:${expected.project}",
        ).forEach { response ->
            assertThrows(GuestException::class.java) { pty.verify((response + "\n").byteInputStream()) }
        }
        assertThrows(GuestException::class.java) { pty.verify("".byteInputStream()) }
    }

    @Test fun publicLineIsRestrictedFreshAndClosingIsFinal() {
        GuestLogin.generate().use { first ->
            GuestLogin.generate().use { second ->
                assertNotEquals(first.authorizedKey, second.authorizedKey)
                assertTrue(first.authorizedKey.startsWith("from=\"127.0.0.1\",restrict,pty,expiry-time=\""))
                assertTrue(first.authorizedKey.contains("Z\" ecdsa-sha2-nistp256 "))
                assertTrue(first.expiresAt <= Instant.now().plusSeconds(600))
                assertFalse(first.toString().contains(first.authorizedKey))
                first.close()
                assertEquals(GuestFailure.CLOSED, assertThrows(GuestException::class.java) { first.connect(target()) }.reason)
            }
        }
    }
}

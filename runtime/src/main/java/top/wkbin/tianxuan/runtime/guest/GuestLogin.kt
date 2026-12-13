package top.wkbin.tianxuan.runtime.guest

import com.jcraft.jsch.ChannelExec
import com.jcraft.jsch.HostKey
import com.jcraft.jsch.HostKeyRepository
import com.jcraft.jsch.Identity
import com.jcraft.jsch.JSch
import com.jcraft.jsch.KeyPair
import com.jcraft.jsch.Session
import com.jcraft.jsch.SocketFactory
import com.jcraft.jsch.UserInfo
import java.io.Closeable
import java.io.InputStream
import java.io.OutputStream
import java.net.InetAddress
import java.net.InetSocketAddress
import java.net.Proxy
import java.net.Socket
import java.net.SocketTimeoutException
import java.security.MessageDigest
import java.time.Instant
import java.time.ZoneOffset
import java.time.format.DateTimeFormatter
import java.util.Base64
import java.util.Locale
import java.util.Timer
import java.util.concurrent.atomic.AtomicBoolean
import kotlin.concurrent.schedule

private const val HOST = "127.0.0.1"
private const val EC = "ecdsa-sha2-nistp256"
private const val CONNECT_MS = 6500

/**
 * A single, foreground, opt-in guest login. Blocking operations belong on IO.
 * No password, identity file, known_hosts file, proxy, SSH agent, port forwarding or service control.
 * The owner closes this object on cancel / leaving the UI. No raw SSH error is passed to the UI.
 */
class GuestLogin private constructor(
    private val client: JSch,
    private val key: LoginKey,
) : Closeable {
    companion object {
        fun generate(): GuestLogin {
            val client = JSch()
            return GuestLogin(client, LoginKey(KeyPair.genKeyPair(client, KeyPair.ECDSA, 256)))
        }
    }

    val expiresAt: Instant = key.expiresAt
    val authorizedKey: String = key.authorizedKey
    private val used = AtomicBoolean()
    private val closed = AtomicBoolean()
    private val socket = Socket(Proxy.NO_PROXY)
    @Volatile private var session: Session? = null

    /** Never make a second attempt automatically, even with the same target. */
    fun connect(target: GuestTarget): GuestTerminal {
        if (!used.compareAndSet(false, true) || closed.get()) throw GuestException(GuestFailure.CLOSED)
        if (key.expired()) {
            close()
            throw GuestException(GuestFailure.EXPIRED)
        }
        val pin = PinnedHost(target)
        val timer = Timer("guest-connection-limit", true)
        val timedOut = AtomicBoolean()
        val waiting = AtomicBoolean(true)
        timer.schedule(15_000L) {
            if (waiting.compareAndSet(true, false)) {
                timedOut.set(true)
                close()
            }
        }
        var authenticated = false
        var opened = false
        try {
            client.hostKeyRepository = pin
            client.addIdentity(key, null)
            val ssh = client.getSession(target.user, HOST, target.port)
            session = ssh
            ssh.setSocketFactory(LoopbackOnly(socket, target.port))
            ssh.setConfig("StrictHostKeyChecking", "yes")
            ssh.setConfig("PreferredAuthentications", "publickey")
            ssh.setConfig("MaxAuthTries", "1")
            ssh.setConfig("server_host_key", EC)
            ssh.setConfig("PubkeyAcceptedAlgorithms", EC)
            ssh.setConfig("kex", "ecdh-sha2-nistp256")
            ssh.setConfig("CheckKexes", "ecdh-sha2-nistp256")
            ssh.setConfig("CheckSignatures", EC)
            ssh.setConfig("CheckCiphers", "aes128-ctr")
            for (direction in listOf("c2s", "s2c")) {
                ssh.setConfig("cipher.$direction", "aes128-ctr")
                ssh.setConfig("mac.$direction", "hmac-sha2-256-etm@openssh.com")
            }
            ssh.connect(CONNECT_MS)
            // JSch sends the protocol's mandatory initial "none" inquiry. Reject a server that
            // accepted it instead of actually requesting this single-use public-key proof.
            if (!pin.matched || !key.signed) throw GuestException(GuestFailure.AUTH)
            client.removeAllIdentity()
            authenticated = true
            ssh.serverAliveInterval = 20_000
            ssh.serverAliveCountMax = 2
            val protocol = GuestHandshake(target)
            val channel = ssh.openChannel("exec") as ChannelExec
            channel.setPty(true)
            channel.setPtyType("xterm-256color", 80, 24, 0, 0)
            channel.setXForwarding(false)
            channel.setAgentForwarding(false)
            channel.setCommand(protocol.command)
            val input = channel.inputStream
            val output = channel.outputStream
            channel.connect(CONNECT_MS)
            val uid = protocol.verify(input)
            if (!waiting.compareAndSet(true, false) || closed.get()) throw GuestException(GuestFailure.CLOSED)
            opened = true
            return SshPty(target, uid, channel, input, output, this)
        } catch (e: Exception) {
            val reason = when {
                timedOut.get() || generateSequence<Throwable>(e) { it.cause }.take(6).any { it is SocketTimeoutException } -> GuestFailure.TIMEOUT
                closed.get() -> GuestFailure.CLOSED
                pin.rejected -> GuestFailure.PIN
                !pin.matched -> GuestFailure.UNREACHABLE
                key.expired() && !authenticated -> GuestFailure.EXPIRED
                !authenticated -> GuestFailure.AUTH
                e is GuestException -> e.reason
                else -> GuestFailure.CHECK
            }
            throw GuestException(reason)
        } finally {
            timer.cancel()
            key.clear()
            if (!opened) close()
        }
    }

    override fun close() {
        closed.set(true)
        key.clear()
        runCatching { socket.close() }
        runCatching { session?.disconnect() }
    }
}

private class SshPty(
    override val target: GuestTarget,
    override val uid: Int,
    private val channel: ChannelExec,
    private val input: InputStream,
    private val output: OutputStream,
    private val login: GuestLogin,
) : GuestTerminal {
    override fun read(bytes: ByteArray): Int = input.read(bytes)
    override fun write(bytes: ByteArray) {
        require(bytes.size <= 8192)
        output.write(bytes)
        output.flush()
    }
    override fun resize(columns: Int, rows: Int) {
        channel.setPtySize(columns.coerceIn(10, 320), rows.coerceIn(2, 160), 0, 0)
    }
    override fun close() = login.close()
}

private class LoopbackOnly(private val socket: Socket, private val expectedPort: Int) : SocketFactory {
    override fun createSocket(host: String, port: Int): Socket {
        check(host == HOST && port == expectedPort)
        socket.connect(InetSocketAddress(InetAddress.getByAddress(byteArrayOf(127, 0, 0, 1)), port), CONNECT_MS)
        return socket
    }
    override fun getInputStream(socket: Socket): InputStream = socket.getInputStream()
    override fun getOutputStream(socket: Socket): OutputStream = socket.getOutputStream()
}

internal class PinnedHost(target: GuestTarget) : HostKeyRepository {
    private val expected = Base64.getDecoder().decode(target.fingerprint.substringAfter(':'))
    private val authority = "[$HOST]:${target.port}"
    var matched = false
        private set
    var rejected = false
        private set

    override fun check(host: String, key: ByteArray): Int {
        matched = host == authority && MessageDigest.isEqual(expected, MessageDigest.getInstance("SHA-256").digest(key))
        rejected = !matched
        return if (matched) HostKeyRepository.OK else HostKeyRepository.CHANGED
    }
    override fun add(key: HostKey?, info: UserInfo?) = error("Read-only pin")
    override fun remove(host: String?, type: String?) = error("Read-only pin")
    override fun remove(host: String?, type: String?, key: ByteArray?) = error("Read-only pin")
    override fun getKnownHostsRepositoryID(): String = "manual-loopback-pin"
    override fun getHostKey(): Array<HostKey> = emptyArray()
    override fun getHostKey(host: String?, type: String?): Array<HostKey> = emptyArray()
}

private class LoginKey(private var pair: KeyPair?) : Identity {
    private val publicBlob = checkNotNull(pair).publicKeyBlob
    private val created = System.nanoTime()
    val expiresAt: Instant = Instant.now().plusSeconds(600)
    private val expiry = DateTimeFormatter.ofPattern("yyyyMMddHHmmss'Z'", Locale.ROOT)
        .withZone(ZoneOffset.UTC).format(expiresAt)
    val authorizedKey = "from=\"$HOST\",restrict,pty,expiry-time=\"$expiry\" " +
        "$EC ${Base64.getEncoder().encodeToString(publicBlob)} tianxuan-$expiry"
    var signed = false
        private set

    fun expired(): Boolean = !Instant.now().isBefore(expiresAt) || System.nanoTime() - created >= 600_000_000_000L

    @Synchronized
    override fun getSignature(data: ByteArray): ByteArray? {
        if (expired() || signed) return null
        val signature = pair?.getSignature(data) ?: return null
        signed = true
        clear()
        return signature
    }

    @Synchronized
    override fun clear() {
        pair?.dispose()
        pair = null
    }

    override fun getPublicKeyBlob(): ByteArray = publicBlob
    override fun getAlgName(): String = EC
    override fun getName(): String = "guest-session"
    override fun setPassphrase(passphrase: ByteArray?) = false
    override fun isEncrypted(): Boolean = false
}

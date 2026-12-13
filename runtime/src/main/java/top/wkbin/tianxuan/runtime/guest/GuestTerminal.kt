package top.wkbin.tianxuan.runtime.guest

import java.io.Closeable
import java.io.InputStream
import java.util.Base64
import java.util.UUID

/** Manual-only guest session. Deliberately not LinuxRuntime, LinuxSession or a workspace ID. */
interface GuestTerminal : Closeable {
    val uid: Int
    val target: GuestTarget
    fun read(bytes: ByteArray): Int
    fun write(bytes: ByteArray)
    fun resize(columns: Int, rows: Int)
}

enum class GuestFailure { USER, PORT, FINGERPRINT, PROJECT, EXPIRED, CLOSED, UNREACHABLE, PIN, AUTH, CHECK, TIMEOUT }

class GuestException(val reason: GuestFailure) : Exception(reason.name)

private fun requireGuest(ok: Boolean, error: GuestFailure) {
    if (!ok) throw GuestException(error)
}

/** Host is intentionally not configurable. The project is a starting directory, NOT a jail. */
class GuestTarget(val user: String, val port: Int, val fingerprint: String, val project: String) {
    init {
        requireGuest(user.matches(Regex("[a-z_][a-z0-9_-]{0,31}")) && user != "root", GuestFailure.USER)
        requireGuest(port in 1024..65535, GuestFailure.PORT)
        requireGuest(fingerprint.matches(Regex("SHA256:[A-Za-z0-9+/]{43}")), GuestFailure.FINGERPRINT)
        val encoded = fingerprint.substringAfter(':')
        requireGuest(
            Base64.getEncoder().withoutPadding().encodeToString(Base64.getDecoder().decode(encoded)) == encoded,
            GuestFailure.FINGERPRINT,
        )
        requireGuest(
            project.startsWith('/') && project.length <= 512 && project.toByteArray().size <= 512 &&
                project.substring(1).split('/').all { part ->
                    part.isNotBlank() && part != "." && part != ".." &&
                        part.all { it.isLetterOrDigit() || it in "_. +@-" }
                },
            GuestFailure.PROJECT,
        )
    }
}

/**
 * Same PTY from verification through interactive use. Only validated, single-quoted positional
 * parameters reach the fixed POSIX wrapper. Neither an arbitrary command nor environment variables
 * can be supplied by callers. No login files after the check; refuse set-id elevation in this PTY.
 */
internal class GuestHandshake(private val target: GuestTarget) {
    val challenge = "TXG1-" + UUID.randomUUID().toString().replace("-", "")
    val command: String
        get() {
            val script = """
                uid=${'$'}(command -p id -u) || exit 1
                if ! [ "${'$'}uid" -ge 1000 ] || ! [ "${'$'}uid" -le 60000 ] ||
                   ! [ "${'$'}(command -p id -ru)" = "${'$'}uid" ] || ! [ "${'$'}(command -p id -g)" -gt 0 ] ||
                   ! [ "${'$'}(command -p id -un)" = "${'$'}2" ]; then
                    printf "%s:USER\n" "${'$'}1"
                    exit 1
                fi
                if ! cd -P "${'$'}3" 2>/dev/null || ! [ "${'$'}(pwd -P)" = "${'$'}3" ]; then
                    printf "%s:PROJECT\n" "${'$'}1"
                    exit 1
                fi
                unset ENV BASH_ENV
                printf "%s:READY:%s:%s\n" "${'$'}1" "${'$'}uid" "${'$'}(pwd -P)"
                exec /bin/sh -i
            """.trimIndent()
            return "exec /usr/bin/setpriv --no-new-privs /bin/sh -c '$script' tx '$challenge' '${target.user}' '${target.project}'"
        }

    fun verify(input: InputStream): Int {
        val buffer = ByteArray(640)
        var size = 0
        while (size < buffer.size) {
            val byte = input.read()
            if (byte == -1) break
            if (byte == 10) {
                val line = String(buffer, 0, size, Charsets.UTF_8).removeSuffix("\r")
                if (line == "$challenge:USER") throw GuestException(GuestFailure.USER)
                if (line == "$challenge:PROJECT") throw GuestException(GuestFailure.PROJECT)
                val parts = line.split(':', limit = 4)
                requireGuest(parts.size == 4 && parts[0] == challenge && parts[1] == "READY", GuestFailure.CHECK)
                val uid = parts[2].toIntOrNull() ?: throw GuestException(GuestFailure.CHECK)
                requireGuest(uid in 1000..60000 && parts[2] == uid.toString(), GuestFailure.USER)
                requireGuest(parts[3] == target.project, GuestFailure.PROJECT)
                return uid
            }
            buffer[size++] = byte.toByte()
        }
        throw GuestException(GuestFailure.CHECK)
    }
}

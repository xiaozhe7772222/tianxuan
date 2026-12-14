package top.wkbin.tianxuan.flutter

import java.net.URI
import java.util.Locale

internal const val BROWSER_CHANNEL = "top.wkbin.tianxuan.front/browser"
internal const val BROWSER_VIEW = "top.wkbin.tianxuan.front/browser-view"

internal class BrowserRejected(val code: String) : RuntimeException()

/** UI commands only. No reflection, remote target parameter or raw engine pass-through. */
internal class BrowserCommand(
    val action: String,
    val view: Int = -1,
    val active: Int = 0,
    val target: Int = 0,
    val url: String? = null,
) {
    companion object {
        fun parse(method: String, arguments: Any?): BrowserCommand {
            val args = arguments as? Map<*, *> ?: reject()
            if (args["v"] != 1) reject()
            if (method == "refreshPermissions" && args.size == 1) return BrowserCommand(method)
            val view = args["view"] as? Int ?: reject()
            val active = args["active"] as? Int ?: reject()
            if (view < 0 || active < 0) reject()
            return when (method) {
                "open" -> {
                    if (args.size != 4) reject()
                    val url = BrowserAddress.navigation(args["url"] as? String ?: reject())
                        ?: throw BrowserRejected("bad_address")
                    BrowserCommand(method, view, active, url = url)
                }
                "selectTab" -> {
                    val target = args["target"] as? Int ?: reject()
                    if (target <= 0 || args.size != 4) reject()
                    BrowserCommand(method, view, active, target)
                }
                "back", "forward", "refresh", "newTab", "closeTab", "inspectHome" -> {
                    if (args.size != 3 || active == 0 && method != "newTab") reject()
                    BrowserCommand(method, view, active)
                }
                else -> reject()
            }
        }

        private fun reject(): Nothing = throw BrowserRejected("invalid_request")
    }
}

/** URL inputs stay one-way. Never emit a path, query, fragment, credentials or raw title. */
internal object BrowserAddress {
    private val scheme = Regex("^[a-zA-Z][a-zA-Z0-9+.-]*:")
    private val ambiguous = Regex("[\\\\\\p{Cc}\\p{Cf}\\s]")

    fun navigation(input: String): String? {
        if (input.length > 4096) return null
        val text = input.trim(' ')
        if (text.equals("about:blank", ignoreCase = true)) return "about:blank"
        if (text.isEmpty() || text.startsWith("/") || ambiguous.containsMatchIn(text)) return null
        val full = if (scheme.containsMatchIn(text)) text else "https://$text"
        val uri = http(full) ?: return null
        return uri.scheme.lowercase(Locale.ROOT) + full.substring(uri.scheme.length)
    }

    fun origin(value: String?): String? {
        if (value == "about:blank") return value
        val uri = http(value ?: return null) ?: return null
        return uri.scheme.lowercase(Locale.ROOT) + "://" + uri.rawAuthority.lowercase(Locale.ROOT)
    }

    private fun http(value: String): URI? {
        if (value.length > 8192 || ambiguous.containsMatchIn(value)) return null
        val uri = runCatching { URI(value) }.getOrNull() ?: return null
        if (uri.scheme?.lowercase(Locale.ROOT) !in setOf("http", "https")) return null
        val host = uri.host ?: return null
        if (uri.rawUserInfo != null || host.length !in 1..253 || '%' in host) return null
        val port = uri.port
        if (port != -1 && port !in 1..65535) return null
        val authority = host + if (port == -1) "" else ":$port"
        if (!authority.equals(uri.rawAuthority, ignoreCase = true)) return null
        return uri
    }
}

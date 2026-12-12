package top.wkbin.tianxuan.core.network

import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.contentOrNull
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull
import top.wkbin.tianxuan.core.model.AppUpdateInfo

/**
 * 版本清单解析。字段与 GitHub Releases API 同构，
 * 因此自建服务与 GitHub 可共用同一套解析逻辑。
 */
internal object UpdateManifestParser {

    private val json = Json { ignoreUnknownKeys = true; isLenient = true }

    /** 解析 latest 清单；返回 null 表示该地址不是可用的版本清单 */
    fun parseLatest(body: String, currentVersionName: String, fallbackUrl: String): AppUpdateInfo? {
        val root = parseObject(body) ?: return null
        val tagName = root.str("tag_name")
        if (tagName.isBlank()) return null

        val latestVersion = tagName.removePrefix("v").trim()
        if (latestVersion.isBlank()) return null
        val assets = root["assets"]?.takeUnless { it is JsonNull }
        if (assets != null && assets !is JsonArray) return null
        val candidates = assets.orEmpty().filterIsInstance<JsonObject>()
            .filter { it.str("name").endsWith(".apk", ignoreCase = true) }
            .filterNot { it.str("name").contains("unsigned", ignoreCase = true) }
            .filter { validUpdateUrl(it.str("browser_download_url")) }
        // 同一发布有多个 APK 时，优先项目正式包；无法消除歧义就只提供发布页。
        val apk = candidates.singleOrNull() ?: candidates.singleOrNull {
            it.str("name").equals("TianXuan-arm64-v$latestVersion.apk", ignoreCase = true)
        }
        val size = apk?.optionalNumber("size")
        val versionCode = root.optionalNumber("versionCode")
        if ((size != null && size !in 1L..MAX_UPDATE_BYTES) || (versionCode != null && versionCode <= 0L)) return null
        // 自建服务用 sha256；GitHub 使用 digest: "sha256:…"。两者都存在时必须一致。
        val selfHash = apk?.optionalText("sha256")?.lowercase()
        val githubHash = apk?.optionalText("digest")?.lowercase()?.let {
            if (!it.startsWith("sha256:")) return null
            it.removePrefix("sha256:")
        }
        if (selfHash != null && githubHash != null && selfHash != githubHash) return null
        val releaseUrl = root.str("html_url").takeIf(::validUpdateUrl)
            ?: fallbackUrl.takeIf(::validUpdateUrl) ?: AppUpdateManager.RELEASES_URL

        return AppUpdateInfo(
            currentVersion = currentVersionName,
            latestVersion = latestVersion,
            hasUpdate = isNewerVersion(latestVersion, currentVersionName),
            releaseTitle = root.str("name").ifBlank { tagName },
            releaseNotes = root.str("body"),
            releaseUrl = releaseUrl,
            apkDownloadUrl = apk?.str("browser_download_url"),
            apkSizeBytes = size,
            apkSha256 = githubHash ?: selfHash,
            apkVersionCode = versionCode,
            publishedAt = root.str("published_at"),
        )
    }

    /** 解析单个 tag 的清单（取更新说明用）；失败返回 null */
    fun parseTagNotes(body: String, expectedTag: String? = null): String? {
        val root = parseObject(body) ?: return null
        if (expectedTag != null && root.str("tag_name") != expectedTag) return null
        return root.str("body").takeIf { it.isNotBlank() }
    }

    private fun parseObject(body: String) =
        runCatching { json.parseToJsonElement(body) as? JsonObject }.getOrNull()

    private fun JsonObject.str(key: String): String = (this[key] as? JsonPrimitive)?.contentOrNull.orEmpty()

    // 区分“未提供”与“提供了非法值”：后者不可绕过边界或摘要校验。
    private fun JsonObject.optionalText(key: String): String? =
        this[key]?.takeUnless { it is JsonNull }?.let { str(key).trim() }

    private fun JsonObject.optionalNumber(key: String): Long? =
        optionalText(key)?.let { it.toLongOrNull() ?: -1L }

    /**
     * 语义化版本比对：latest > current 返回 true。
     * 非数字后缀（如 `-dev`、`-rc1`）按其前置数字段参与比较。
     */
    fun isNewerVersion(latest: String, current: String): Boolean {
        if (latest.isBlank() || current.isBlank()) return false
        val a = parts(latest)
        val b = parts(current)
        for (i in 0 until maxOf(a.size, b.size)) {
            val l = a.getOrElse(i) { 0 }
            val c = b.getOrElse(i) { 0 }
            if (l > c) return true
            if (l < c) return false
        }
        return false
    }

    private fun parts(v: String): List<Int> =
        v.split('.').mapNotNull { it.takeWhile { c -> c.isDigit() }.toIntOrNull() }
}

internal fun validUpdateUrl(url: String): Boolean {
    if (!url.startsWith("https://", ignoreCase = true) || url.any { it.isISOControl() }) return false
    val parsed = url.toHttpUrlOrNull() ?: return false
    return parsed.isHttps && parsed.username.isEmpty() && parsed.password.isEmpty()
}

package top.wkbin.tianxuan.core.tools

import top.wkbin.tianxuan.core.common.text.safeTake
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.JsonObject
import okhttp3.OkHttpClient
import okhttp3.Request

class AgentModelDiscovery(
    private val http: OkHttpClient,
) {
    private val json = Json { ignoreUnknownKeys = true }

    suspend fun discover(
        provider: AgentProviderDefinition,
        baseUrl: String,
        apiKey: String?,
    ): List<String> = withContext(Dispatchers.IO) {
        val cleanBaseUrl = ProviderEndpointPolicy.normalizeUrl(baseUrl)
        val url = when {
            provider.id == "custom" -> "${cleanBaseUrl.trimEnd('/')}/models"
            cleanBaseUrl.isNotBlank() && cleanBaseUrl.trimEnd('/') != provider.baseUrl.trimEnd('/') -> "${cleanBaseUrl.trimEnd('/')}/models"
            provider.modelsUrl.isNotBlank() -> provider.modelsUrl
            else -> "${provider.baseUrl.trimEnd('/')}/models"
        }
        val targetUrl = ProviderEndpointPolicy.normalizeUrl(url)
        require(targetUrl.isNotBlank() && ProviderEndpointPolicy.isSafeBaseUrl(targetUrl)) { "模型发现地址不安全或为空" }
        val isAnthropic = provider.protocol == ProviderProtocol.ANTHROPIC ||
            targetUrl.contains("api.anthropic.com") ||
            provider.name.contains("anthropic", ignoreCase = true) ||
            provider.name.contains("claude", ignoreCase = true)
        // Callers may display the message or log the whole exception chain. Never retain remote diagnostics.
        val reply = try {
            fetch(targetUrl, apiKey, isAnthropic)
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (_: Exception) {
            throw ModelDiscoveryResponseException("获取模型列表失败，请检查接口地址、密钥和网络")
        }
        if (reply.code !in 200..299) {
            throw ModelDiscoveryResponseException("获取模型失败 HTTP ${reply.code}")
        }
        val body = reply.body ?: throw ModelDiscoveryResponseException("模型接口响应过大")
        if (looksLikeHtml(body)) {
            throw ModelDiscoveryResponseException("模型接口返回了网页而不是 JSON（HTTP ${reply.code}）")
        }
        val root = runCatching { json.parseToJsonElement(body) as? JsonObject }
            .getOrElse { throw ModelDiscoveryResponseException("模型接口返回的 JSON 无法解析") }
            ?: throw ModelDiscoveryResponseException("模型接口返回的 JSON 顶层不是对象")
        val ids = runCatching {
            root["data"]?.jsonArray?.mapNotNull { it.jsonObject["id"]?.jsonPrimitive?.content }
                ?: root["models"]?.jsonArray?.mapNotNull { item ->
                    val obj = item.jsonObject
                    obj["name"]?.jsonPrimitive?.content ?: obj["model"]?.jsonPrimitive?.content
                }.orEmpty()
        }.getOrElse {
            throw ModelDiscoveryResponseException("模型接口返回的 JSON 结构不符合预期")
        }
        ids.filter(::isAgentModel).distinct().sorted()
    }

    private class CatalogReply(val code: Int, val body: String? = null)

    private fun fetch(targetUrl: String, apiKey: String?, isAnthropic: Boolean): CatalogReply {
        val request = Request.Builder().url(targetUrl)
            .apply {
                when {
                    isAnthropic -> {
                        // Anthropic 模型列表接口用 x-api-key 而非 Bearer
                        if (!apiKey.isNullOrBlank()) header("x-api-key", apiKey)
                        header("anthropic-version", "2023-06-01")
                    }
                    else -> if (!apiKey.isNullOrBlank()) header("Authorization", "Bearer $apiKey")
                }
            }
            .get().build()
        return http.newCall(request).execute().use { response ->
            // Status takes precedence over size. Never decode an error response.
            if (!response.isSuccessful || response.body.contentLength() > MAX_RESPONSE_BYTES) {
                return@use CatalogReply(response.code)
            }
            // One extra byte detects chunked or decompressed responses with a valid but truncated prefix.
            response.peekBody(MAX_RESPONSE_BYTES + 1).use { snapshot ->
                CatalogReply(response.code, if (snapshot.contentLength() > MAX_RESPONSE_BYTES) null else snapshot.string())
            }
        }
    }

    private fun looksLikeHtml(body: String): Boolean {
        val prefix = body.trimStart().safeTake(32).lowercase()
        return prefix.startsWith("<!doctype html") || prefix.startsWith("<html")
    }

    private fun isAgentModel(id: String): Boolean {
        val value = id.lowercase()
        return MEDIA_OR_NON_CHAT.none { token -> value.contains(token) }
    }

    private companion object {
        const val MAX_RESPONSE_BYTES = 4L * 1024 * 1024
        val MEDIA_OR_NON_CHAT = listOf(
            "embedding", "embed-", "rerank", "whisper", "tts", "speech", "audio",
            "image", "imagen", "dall-e", "flux", "stable-diffusion", "recraft",
            "video", "veo", "sora", "moderation", "guard", "classifier",
        )
    }
}

class ModelDiscoveryResponseException(message: String, cause: Throwable? = null) :
    IllegalStateException(message, cause)

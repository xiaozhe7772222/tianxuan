package top.wkbin.tianxuan.harness.knowledge

import java.io.IOException
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.withContext
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonArray
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.int
import okhttp3.HttpUrl
import okhttp3.HttpUrl.Companion.toHttpUrl
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody

/**
 * 调用 OpenAI 兼容的 /embeddings 端点，把文本转成向量。
 *
 * 复用 chat 通路的 [OkHttpClient] 与 baseUrl/apiKey（来自 [top.wkbin.tianxuan.core.tools.ProviderRepository]），
 * 不引入额外依赖。
 */
class EmbeddingClient(
    private val okHttpClient: OkHttpClient,
    private val json: Json = Json { ignoreUnknownKeys = true },
) {

    @Serializable
    private data class EmbeddingResponse(val data: List<EmbeddingItem>)

    @Serializable
    private data class EmbeddingItem(val embedding: List<Float>, val index: Int? = null)

    @OptIn(kotlinx.coroutines.InternalCoroutinesApi::class)
    suspend fun embed(
        texts: List<String>,
        baseUrl: String,
        apiKey: String?,
        model: String = DEFAULT_MODEL,
        endpointSuffix: String = "/embeddings",
    ): List<FloatArray> = withContext(Dispatchers.IO) {
        if (texts.isEmpty()) return@withContext emptyList()
        val requestBody = buildJsonObject {
            put("model", JsonPrimitive(model))
            put("input", buildJsonArray { texts.forEach { add(JsonPrimitive(it)) } })
        }.toString().toRequestBody(JSON_MEDIA_TYPE)

        val endpoint = endpoint(baseUrl, endpointSuffix)
        val request = Request.Builder()
            .url(endpoint)
            .apply { apiKey?.takeIf { it.isNotBlank() }?.let { header("Authorization", "Bearer $it") } }
            .post(requestBody)
            .build()

        val call = okHttpClient.newBuilder().followRedirects(false).build().newCall(request)
        val cancelHandle = coroutineContext[Job]?.invokeOnCompletion(onCancelling = true) { call.cancel() }
        try {
            call.execute().use { response ->
                // 限制响应体积：异常/恶意端点返回超大 body 会 OOM（与 AgentModelConnectionTester 同口径）
                if (response.body.contentLength() > MAX_RESPONSE_BYTES) {
                    throw IOException("嵌入接口响应过大（超过 ${MAX_RESPONSE_BYTES / 1024 / 1024}MB），请检查嵌入服务是否正常")
                }
                if (!response.isSuccessful) {
                    // Error bodies can echo both private documents and authorization details.
                    throw IOException("嵌入接口返回 HTTP ${response.code}，请检查提供商、模型名与端点")
                }
                val body = response.peekBody(MAX_RESPONSE_BYTES).string()
                val parsed = runCatching { json.decodeFromString(EmbeddingResponse.serializer(), body) }
                    .getOrElse { parseEmbeddingsManually(body) }
                val items = if (parsed.data.none { it.index != null }) parsed.data else parsed.data.sortedBy { it.index }
                val dimensions = items.firstOrNull()?.embedding?.size ?: 0
                require(items.size == texts.size && dimensions > 0) { "嵌入结果不完整" }
                val indexed = items.any { it.index != null }
                items.mapIndexed { index, item ->
                    require(!indexed || index == item.index) { "嵌入返回顺序不明确" }
                    require(item.embedding.size == dimensions && item.embedding.all { it.isFinite() } &&
                        item.embedding.any { it != 0f }) { "嵌入向量不可用" }
                    item.embedding.toFloatArray()
                }
            }
        } catch (c: CancellationException) {
            throw c
        } catch (e: java.net.SocketException) {
            val maskedEndpoint = endpoint.scheme
            throw IOException(
                "嵌入连接被关闭（Socket closed）：请检查激活模型的 Base URL 是否可访问、网络是否受限、以及 API Key 是否有效（端点: $maskedEndpoint）",
                e,
            )
        } catch (e: java.net.UnknownHostException) {
            throw IOException("嵌入连接失败：无法解析主机（请检查 Base URL 拼写与设备网络）", e)
        } finally {
            cancelHandle?.dispose()
        }
    }

    /** 备用解析：某些 provider 返回非标准结构时降级到直接取 data[].embedding。 */
    private fun parseEmbeddingsManually(body: String): EmbeddingResponse {
        val obj = json.parseToJsonElement(body).jsonObject
        val data = obj["data"]?.jsonArray ?: throw IOException("Embedding response missing 'data' field")
        val items = data.map { entry ->
            val embedding = entry.jsonObject["embedding"]?.jsonArray
                ?: throw IOException("Embedding item missing 'embedding' field")
            EmbeddingItem(embedding.map { it.jsonPrimitive.content.toFloat() }, entry.jsonObject["index"]?.jsonPrimitive?.int)
        }
        return EmbeddingResponse(items)
    }

    companion object {
        /** The cache and transport must agree on the canonical target, including the actual path. */
        internal fun endpoint(baseUrl: String, suffix: String): HttpUrl {
            val base = baseUrl.toHttpUrl()
            val target = (baseUrl.trimEnd('/') + "/" + suffix.trimStart('/')).toHttpUrl()
            require(target.host == base.host && target.port == base.port && target.scheme == base.scheme &&
                target.username.isEmpty() && target.password.isEmpty() &&
                (target.isHttps || target.host == "127.0.0.1" || target.host == "localhost")) {
                "请使用 HTTPS 或本机嵌入服务"
            }
            return target
        }

        private val JSON_MEDIA_TYPE = "application/json".toMediaType()
        const val DEFAULT_MODEL = "text-embedding-3-small"
        const val DEFAULT_ENDPOINT_SUFFIX = "/embeddings"
        /** 嵌入响应上限：批量嵌入大文本时响应可能较大，但 16MB 足够覆盖万级 chunk。 */
        private const val MAX_RESPONSE_BYTES = 16L * 1024 * 1024
    }
}

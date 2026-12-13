package top.wkbin.tianxuan.core.tools

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody

/** Status only. Provider error bodies can echo request data and do not belong in logs. */
class ModelConnectionHttpFailure(val statusCode: Int) : IllegalStateException("HTTP $statusCode")

class AgentModelConnectionTester(private val http: OkHttpClient) {
    suspend fun test(
        baseUrl: String,
        model: String,
        apiKey: String?,
        useResponsesApi: Boolean = false,
        protocol: ProviderProtocol = ProviderProtocol.OPENAI,
        providerName: String? = null,
    ) = withContext(Dispatchers.IO) {
        val cleanBaseUrl = ProviderEndpointPolicy.normalizeUrl(baseUrl)
        require(cleanBaseUrl.isNotBlank() && ProviderEndpointPolicy.isSafeBaseUrl(cleanBaseUrl)) { "Base URL 不安全或为空" }
        val isAnthropic = protocol == ProviderProtocol.ANTHROPIC ||
            cleanBaseUrl.trimEnd('/').contains("api.anthropic.com") ||
            providerName?.contains("anthropic", ignoreCase = true) == true ||
            providerName?.contains("claude", ignoreCase = true) == true
        if (model.isBlank()) {
            testModelCatalog(cleanBaseUrl, apiKey, isAnthropic)
        } else if (isAnthropic) {
            testAnthropic(cleanBaseUrl, model, apiKey)
        } else if (useResponsesApi) {
            testResponses(cleanBaseUrl, model, apiKey)
        } else {
            testOpenAi(cleanBaseUrl, model, apiKey)
        }
    }

    private fun testModelCatalog(baseUrl: String, apiKey: String?, isAnthropic: Boolean) {
        val request = Request.Builder().url("${baseUrl.trimEnd('/')}/models")
            .apply {
                if (isAnthropic) {
                    header("anthropic-version", "2023-06-01")
                    if (!apiKey.isNullOrBlank()) header("x-api-key", apiKey)
                } else if (!apiKey.isNullOrBlank()) {
                    header("Authorization", "Bearer $apiKey")
                }
            }
            .get()
            .build()
        checkConnection(request)
    }

    private fun testOpenAi(baseUrl: String, model: String, apiKey: String?) {
        val body = """{"model":"${model.replace("\\", "\\\\").replace("\"", "\\\"")}","messages":[{"role":"user","content":"Reply with OK"}],"max_tokens":8}"""
        val request = Request.Builder().url("${baseUrl.trimEnd('/')}/chat/completions")
            .header("Content-Type", "application/json")
            .apply { if (!apiKey.isNullOrBlank()) header("Authorization", "Bearer $apiKey") }
            .post(body.toRequestBody("application/json".toMediaType())).build()
        checkConnection(request)
    }

    /** 按"使用 Responses API"开关测试 /responses 端点（与运行时使用同一协议结构）。 */
    private fun testResponses(baseUrl: String, model: String, apiKey: String?) {
        val escapedModel = model.replace("\\", "\\\\").replace("\"", "\\\"")
        val body = """{"model":"$escapedModel","input":[{"role":"user","content":[{"type":"input_text","text":"Reply with OK"}]}],"max_output_tokens":8}"""
        val request = Request.Builder().url("${baseUrl.trimEnd('/')}/responses")
            .header("Content-Type", "application/json")
            .apply { if (!apiKey.isNullOrBlank()) header("Authorization", "Bearer $apiKey") }
            .post(body.toRequestBody("application/json".toMediaType())).build()
        checkConnection(request)
    }

    private fun testAnthropic(baseUrl: String, model: String, apiKey: String?) {
        val body = """{"model":"${model.replace("\\", "\\\\").replace("\"", "\\\"")}","max_tokens":16,"messages":[{"role":"user","content":"Reply with OK"}]}"""
        val request = Request.Builder().url("${baseUrl.trimEnd('/')}/messages")
            .header("Content-Type", "application/json")
            .header("anthropic-version", "2023-06-01")
            .apply { if (!apiKey.isNullOrBlank()) header("x-api-key", apiKey) }
            .post(body.toRequestBody("application/json".toMediaType())).build()
        checkConnection(request)
    }

    private fun checkConnection(request: Request) {
        http.newCall(request).execute().use { response ->
            if (!response.isSuccessful) throw ModelConnectionHttpFailure(response.code)
            val limit = 2L * 1024 * 1024
            check(response.body.contentLength() <= limit && response.peekBody(limit + 1).contentLength() <= limit) {
                "连接测试响应过大"
            }
        }
    }
}

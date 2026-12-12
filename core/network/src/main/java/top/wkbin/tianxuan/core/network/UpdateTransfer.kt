package top.wkbin.tianxuan.core.network

import java.io.File
import java.io.IOException
import java.security.MessageDigest
import java.util.concurrent.TimeUnit
import kotlin.coroutines.CoroutineContext
import kotlin.coroutines.resumeWithException
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.suspendCancellableCoroutine
import okhttp3.Call
import okhttp3.Callback
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.Response
import top.wkbin.tianxuan.core.model.AppUpdateInfo

internal const val MAX_UPDATE_BYTES = 512L * 1024 * 1024
private const val MAX_MANIFEST_BYTES = 1024L * 1024
private const val ARCHIVE_PREFIX = "tx-update-"
private const val CACHE_LIFETIME_MS = 24L * 60 * 60 * 1000

/** 仅允许把本次请求的已校验副本交给安装器。失败、取消或启动安装器失败均回收文件。 */
internal class UpdateTransfer(httpClient: OkHttpClient) {
    private val client = httpClient.newBuilder()
        .followSslRedirects(false) // 保留 GitHub 到 HTTPS CDN 的跳转，拒绝降级。
        .callTimeout(15, TimeUnit.MINUTES)
        .build()

    suspend fun manifest(url: String, version: String): String =
        receive(url, version, "application/vnd.github.v3+json, application/json") { response, _ ->
            val body = response.body
            check(body.contentLength() <= MAX_MANIFEST_BYTES && !body.source().request(MAX_MANIFEST_BYTES + 1)) {
                "更新清单超过大小限制"
            }
            body.string()
        }

    suspend fun requestInstall(
        info: AppUpdateInfo,
        directory: File,
        onProgress: (Long, Long?) -> Unit,
        inspect: (File) -> Unit,
        openInstaller: (File) -> Unit,
    ) {
        require(info.hasUpdate && info.latestVersion.isNotBlank()) { "没有可安装的更新" }
        val url = requireNotNull(info.apkDownloadUrl) { "未找到安装包地址" }
        val expectedSize = info.apkSizeBytes
        require(expectedSize == null || expectedSize in 1L..MAX_UPDATE_BYTES) { "安装包大小无效" }
        val expectedDigest = info.apkSha256
        require(expectedDigest == null || expectedDigest.matches(Regex("[0-9a-fA-F]{64}"))) {
            "安装包摘要格式无效"
        }
        val verified = receive(url, info.currentVersion, "*/*", discard = { file: File -> file.delete() }) { response, context ->
            val advertised = response.body.contentLength().takeIf { it >= 0 }
            check(advertised == null || advertised in 1L..MAX_UPDATE_BYTES) { "下载大小超出限制" }
            check(expectedSize == null || advertised == null || expectedSize == advertised) { "下载大小与清单不符" }
            val total = expectedSize ?: advertised
            val limit = total ?: MAX_UPDATE_BYTES
            check(directory.isDirectory || directory.mkdirs() || directory.isDirectory) { "无法创建更新目录" }
            // 系统安装器异步读取成功交接的文件，不能在 startActivity 返回后立即删除。
            val oldest = System.currentTimeMillis() - CACHE_LIFETIME_MS
            directory.listFiles()?.filter {
                it.name.startsWith(ARCHIVE_PREFIX) && it.extension == "apk" && it.lastModified() < oldest
            }?.forEach { it.delete() }
            val file = File.createTempFile(ARCHIVE_PREFIX, ".apk", directory)
            try {
                val digest = MessageDigest.getInstance("SHA-256")
                val input = response.body.byteStream()
                var count = 0L
                file.outputStream().use { output ->
                    val buffer = ByteArray(64 * 1024)
                    while (true) {
                        context.ensureActive()
                        val n = input.read(buffer)
                        if (n < 0) break
                        check(n <= limit - count) { "更新包超过声明大小或安全上限" }
                        output.write(buffer, 0, n)
                        digest.update(buffer, 0, n)
                        count += n
                        onProgress(count, total)
                    }
                }
                check(count > 0 && (total == null || count == total) && file.length() == count) { "更新包下载不完整" }
                if (expectedDigest != null) {
                    val actual = digest.digest().joinToString("") { "%02x".format(it) }
                    check(actual.equals(expectedDigest, ignoreCase = true)) { "安装包摘要与发布清单不符" }
                }
                context.ensureActive()
                inspect(file)
                file
            } catch (error: Throwable) {
                file.delete()
                throw error
            }
        }
        try {
            currentCoroutineContext().ensureActive()
            openInstaller(verified)
        } catch (error: Throwable) {
            verified.delete()
            throw error
        }
    }

    /** OkHttp 后台线程负责读取与验证；取消协程时立即取消正在阻塞的网络调用。 */
    private suspend fun <T> receive(
        url: String,
        version: String,
        accept: String,
        discard: (T) -> Unit = {},
        consume: (Response, CoroutineContext) -> T,
    ): T {
        require(validUpdateUrl(url)) { "更新地址必须使用 HTTPS 且不含登录凭据" }
        val request = Request.Builder().url(url).header("Accept", accept)
            .header("User-Agent", "TianXuan-App/$version").build()
        return suspendCancellableCoroutine { continuation ->
            val call = client.newCall(request)
            continuation.invokeOnCancellation { call.cancel() }
            call.enqueue(object : Callback {
                override fun onFailure(call: Call, e: IOException) {
                    continuation.resumeWithException(IOException("无法连接更新源", e))
                }

                override fun onResponse(call: Call, response: Response) {
                    val result = try {
                        response.use {
                            continuation.context.ensureActive()
                            check(it.code == 200) { "更新源响应 HTTP ${it.code}" }
                            check(validUpdateUrl(it.request.url.toString())) { "更新源跳转地址无效" }
                            consume(it, continuation.context)
                        }
                    } catch (error: Exception) {
                        continuation.resumeWithException(error)
                        return
                    }
                    // 回调已完成但 UI 协程尚未恢复时也可能取消，此时仍由下载方负责清理。
                    continuation.resume(result) { _, unused, _ -> discard(unused) }
                }
            })
        }
    }
}

package top.wkbin.tianxuan.core.network

import android.content.Context
import android.content.Intent
import android.net.Uri
import androidx.core.content.FileProvider
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import okhttp3.OkHttpClient
import top.wkbin.tianxuan.core.model.AppUpdateInfo
import top.wkbin.tianxuan.core.model.Community
import java.io.File

/**
 * 天玄 · 应用版本更新管理器
 *
 * 更新源由 `assets/update_source.properties` 配置（见 [UpdateSourceConfig]）。
 * 私有仓库的 Releases API 对未认证请求返回 404，故默认走自建服务；
 * 其字段与 GitHub Releases API 同构，两端可互换，改源无需改代码。
 */
class AppUpdateManager(
    private val context: Context,
    httpClient: OkHttpClient,
) {
    private val config: UpdateSourceConfig = UpdateSourceConfig.load(context)

    private val repo: String get() = config.repo
    private val transfer = UpdateTransfer(httpClient)

    companion object {
        const val DEFAULT_REPO = UpdateSourceConfig.DEFAULT_REPO

        /** 内测交流群。转发到 [Community]，避免此处成为第二真源 */
        const val QQ_GROUP_ID = Community.QQ_GROUP_ID

        /** 仓库主页，供「关于」页与更新失败时的回退链接使用 */
        val DEFAULT_REPO_URL: String get() = "https://github.com/$DEFAULT_REPO"
        const val RELEASES_URL = "https://github.com/$DEFAULT_REPO/releases"
    }

    /**
     * 请求最新版本信息。按 [UpdateSourceConfig.manifestCandidates] 顺序尝试，
     * 全部失败时抛出最后一个异常。GitHub 端点仅在配置为公开仓库时可用。
     */
    suspend fun checkUpdate(currentVersionName: String): Result<AppUpdateInfo> = withContext(Dispatchers.IO) {
        val candidates = buildList {
            addAll(config.manifestCandidates)
            add(config.githubLatestApi)
        }.distinct()

        var lastError: Throwable = IllegalStateException("未配置任何更新源")
        for (url in candidates) {
            val result = attempt {
                UpdateManifestParser.parseLatest(
                    body = transfer.manifest(url, currentVersionName),
                    currentVersionName = currentVersionName,
                    fallbackUrl = config.versionsUrl.ifBlank { config.repoUrl },
                )
            }
            result.onSuccess { info ->
                if (info != null) return@withContext Result.success(info)
                lastError = IllegalStateException("清单内容不完整")
            }.onFailure { lastError = it }
        }
        Result.failure(lastError)
    }

    /**
     * 读取内置 assets 中的 release_notes.md，用于离线或首次打开时瞬时展示
     */
    fun getBundledReleaseNotes(): String {
        return runCatching {
            context.assets.open("release_notes.md").bufferedReader().use { it.readText() }
        }.getOrDefault("")
    }

    /**
     * 请求指定版本的更新说明。优先自建服务（其 body 取自各版本的 RELEASE_NOTES.md），
     * 失败再试 GitHub tag 端点。
     */
    suspend fun fetchReleaseNotes(versionName: String): Result<String> = withContext(Dispatchers.IO) {
        val clean = versionName.substringBefore('-').trim()
        val tag = if (clean.startsWith("v")) clean else "v$clean"

        val candidates = buildList {
            config.versionsUrl.takeIf { it.isNotBlank() }?.let { add("$it?version=$clean") }
            add("https://api.github.com/repos/$repo/releases/tags/$tag")
        }.distinct()

        var lastError: Throwable = IllegalStateException("未配置更新源")
        for (url in candidates) {
            attempt {
                UpdateManifestParser.parseTagNotes(transfer.manifest(url, versionName), tag)
                    ?: throw IllegalStateException("清单无本版本更新说明")
            }.onSuccess { notes ->
                return@withContext Result.success(notes)
            }.onFailure { lastError = it }
        }
        Result.failure(lastError)
    }

    /**
     * 获取当前版本的更新说明：优先返回内置资源，若有网络且远端有效则返回远端内容
     */
    suspend fun getOrFetchCurrentReleaseNotes(currentVersionName: String): String {
        val bundled = getBundledReleaseNotes()
        val remote = fetchReleaseNotes(currentVersionName).getOrNull()
        return if (!remote.isNullOrBlank()) remote else bundled
    }

    /** 仅由用户点击更新触发。成功只代表打开系统确认页，不代表用户已经安装。 */
    suspend fun downloadAndRequestInstall(
        info: AppUpdateInfo,
        onProgress: (downloadedBytes: Long, totalBytes: Long?) -> Unit,
    ): Result<Unit> = attempt {
        transfer.requestInstall(
            info = info,
            directory = File(context.cacheDir, "updates"),
            onProgress = onProgress,
            inspect = { inspectUpdateApk(context, it, info) },
            openInstaller = ::openInstaller,
        )
    }

    private inline fun <T> attempt(block: () -> T): Result<T> = try {
        Result.success(block())
    } catch (cancelled: CancellationException) {
        throw cancelled
    } catch (error: Exception) {
        Result.failure(error)
    }

    private fun openInstaller(apkFile: File) {
        val uri: Uri = FileProvider.getUriForFile(
            context,
            "${context.packageName}.fileprovider",
            apkFile,
        )

        val intent = Intent(Intent.ACTION_VIEW).apply {
            setDataAndType(uri, "application/vnd.android.package-archive")
            addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        }
        context.startActivity(intent)
    }
}

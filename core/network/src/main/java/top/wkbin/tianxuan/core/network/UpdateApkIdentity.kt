package top.wkbin.tianxuan.core.network

import android.content.Context
import android.content.pm.PackageInfo
import android.content.pm.PackageManager
import java.io.File
import java.security.MessageDigest
import java.util.zip.ZipFile
import top.wkbin.tianxuan.core.model.AppUpdateInfo

/** 只接受当前应用的现用签名集合。历史签名、同名包、清单 SHA-256 均不能代替现用签名。 */
internal data class UpdateApkIdentity(
    val packageName: String,
    val versionCode: Long,
    val versionName: String?,
    val signers: Set<String>,
) {
    fun verifyUpgradeOf(installed: UpdateApkIdentity, info: AppUpdateInfo) {
        check(packageName == installed.packageName) { "安装包和当前应用不是同一包名" }
        check(signers.isNotEmpty() && signers == installed.signers) { "安装包签名与当前应用不符" }
        check(versionCode > installed.versionCode) { "安装包不是更高版本" }
        check(info.apkVersionCode == null || versionCode == info.apkVersionCode) { "安装包版本码与清单不符" }
        val name = versionName?.removePrefix("v")
        val variantName = when {
            packageName.endsWith(".debug") -> name?.removeSuffix("-debug")
            packageName.endsWith(".dev") -> name?.removeSuffix("-dev")
            else -> name
        }
        check(info.latestVersion == name || info.latestVersion == variantName) { "安装包版本与清单不符" }
    }
}

@Suppress("DEPRECATION") // minSdk 29；Int 重载覆盖项目支持的所有系统。
internal fun inspectUpdateApk(context: Context, file: File, info: AppUpdateInfo) {
    val manager = context.packageManager
    val flags = PackageManager.GET_SIGNING_CERTIFICATES
    val current = manager.getPackageInfo(context.packageName, flags)
    val archive = checkNotNull(manager.getPackageArchiveInfo(file.path, flags)) { "无法验证 APK 清单或签名" }
    archive.updateIdentity().verifyUpgradeOf(current.updateIdentity(), info)
    verifyUpdateNativeLibraries(file)
}

internal fun verifyUpdateNativeLibraries(file: File) {
    ZipFile(file).use { zip ->
        check(zip.entries().asSequence().any {
            !it.isDirectory && it.size > 0L && it.name.startsWith("lib/arm64-v8a/") &&
                it.name.count { char -> char == '/' } == 2 && it.name.endsWith(".so")
        }) { "更新包缺少天玄运行所需的 ARM64 原生库" }
    }
}

private fun PackageInfo.updateIdentity(): UpdateApkIdentity {
    val digest = MessageDigest.getInstance("SHA-256")
    val certificates = signingInfo?.apkContentsSigners.orEmpty().mapTo(mutableSetOf()) { cert ->
        digest.digest(cert.toByteArray()).joinToString("") { "%02x".format(it) }
    }
    return UpdateApkIdentity(packageName, longVersionCode, versionName, certificates)
}

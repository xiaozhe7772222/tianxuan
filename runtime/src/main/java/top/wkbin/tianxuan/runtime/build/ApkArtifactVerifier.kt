package top.wkbin.tianxuan.runtime.build

import java.io.File
import java.util.zip.ZipFile

data class ApkArtifactVerification(
    val isValid: Boolean,
    val nativeAbis: Set<String>,
    val rejectedEntries: List<String>,
    val message: String,
)

/** 检查 APK 的基本 ZIP 结构与 ABI。应用签名、Manifest 语义及设备兼容性仍由系统判定。 */
object ApkArtifactVerifier {
    private const val MANIFEST = "AndroidManifest.xml"
    private const val MAX_REPORTED_ENTRIES = 20
    private val dexName = Regex("""classes[0-9]*\.dex""")
    private val allowedAbis = setOf("arm64-v8a")

    private fun invalid(message: String, entries: List<String> = emptyList()) =
        ApkArtifactVerification(false, emptySet(), entries, message)

    fun verify(apk: File): ApkArtifactVerification {
        if (!apk.isFile || apk.length() <= 0L) {
            return invalid("APK 文件不存在或为空")
        }
        return try {
            ZipFile(apk).use { zip ->
                // 纯资源 APK 允许不含 DEX 或 .so，但根部必须有非空的清单文件。
                val manifest = zip.getEntry(MANIFEST)
                if (manifest == null || manifest.isDirectory || manifest.name != MANIFEST) {
                    return invalid("APK 根目录缺少 $MANIFEST")
                }
                if (manifest.size <= 0 || zip.getInputStream(manifest).use { it.read() == -1 }) {
                    return invalid("APK 的 $MANIFEST 为空", listOf(MANIFEST))
                }

                val seen = mutableSetOf<String>()
                val abis = linkedSetOf<String>()
                val rejected = mutableListOf<String>()
                for (entry in zip.entries().asSequence()) {
                    if (entry.isDirectory) continue
                    val name = entry.name
                    val native = name.startsWith("lib/") && name.indexOf('/', 4) >= 0
                    if (name == MANIFEST || name == "resources.arsc" || dexName.matches(name) || native) {
                        if (!seen.add(name)) return invalid("APK 包含重复关键条目：$name", listOf(name))
                    }
                    if (native) {
                        val abi = name.substringAfter('/').substringBefore('/')
                        abis += abi
                        if (abi !in allowedAbis && rejected.size < MAX_REPORTED_ENTRIES) rejected += name
                    }
                }
                if (rejected.isNotEmpty()) {
                    ApkArtifactVerification(
                        isValid = false,
                        nativeAbis = abis,
                        rejectedEntries = rejected,
                        message = "APK 包含非 ARM64 原生库：${abis.filterNot { it in allowedAbis }.joinToString()}。TianXuan 只允许 arm64-v8a。",
                    )
                } else {
                    ApkArtifactVerification(
                        isValid = true,
                        nativeAbis = abis,
                        rejectedEntries = emptyList(),
                        message = if (abis.isEmpty()) "APK 不含原生库，ABI 检查通过" else "APK ABI 检查通过：arm64-v8a",
                    )
                }
            }
        } catch (error: Exception) {
            invalid("APK ZIP 校验失败：${error.message ?: error.javaClass.simpleName}")
        }
    }
}

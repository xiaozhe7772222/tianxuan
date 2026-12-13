package top.wkbin.tianxuan.runtime.build

import java.io.File
import java.nio.file.Files
import java.nio.file.LinkOption.NOFOLLOW_LINKS
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive

/**
 * A build attempt owns one target. Neither the newest APK in the project nor an arbitrary
 * previous debug build is proof of a successful release. Do not walk into assets or caches.
 */
internal class WorkspaceBuildProducts(
    private val directory: File,
    private val flutter: Boolean,
    release: Boolean,
    private val checkActive: () -> Unit = {},
) {
    private val root = directory.canonicalFile
    private val mode = if (release) "release" else "debug"
    // Snapshot raw candidate names even if metadata is missing/stale: a newly emitted JSON
    // file must not turn a pre-existing binary into the product of this build.
    fun snapshot(): Map<File, String> =
        candidates(useMetadata = false).associateWith { it.apkDigest(checkActive) }

    fun select(before: Map<File, String>): WorkspaceApk? {
        var selected: WorkspaceApk? = null
        for (file in candidates(useMetadata = true)) {
            val digest = file.apkDigest(checkActive)
            if (before[file] == digest) continue
            if (selected != null) return null // multiple changed modules/flavors: no safe default
            selected = WorkspaceApk(file, digest)
        }
        return selected
    }

    private fun candidates(useMetadata: Boolean): List<File> {
        check(Files.isDirectory(directory.toPath(), NOFOLLOW_LINKS) && root.isRealDirectory() &&
            directory.canonicalFile == root) { "项目目录已变更" }
        val outputs = mutableListOf<File>()
        var total = 0L
        fun collect(dir: File) {
            if (!dir.isRealDirectory()) return
            val meta = dir.resolve("output-metadata.json")
            val declared = if (!flutter && useMetadata && !Files.notExists(meta.toPath(), NOFOLLOW_LINKS)) {
                variants(meta)
            } else null
            for (file in dir.children()) {
                val name = file.name.lowercase()
                if (!name.endsWith(".apk") || excluded.containsMatchIn(name) || !file.isRealFile()) continue
                if (useMetadata) {
                    if (flutter && !name.startsWith("app-")) continue
                    if (declared != null) {
                        if (file.name !in declared) continue
                        if (explicitVariant.containsMatchIn(name) && !name.endsWith("-$mode.apk")) continue
                    } else if (!name.endsWith("-$mode.apk")) continue
                }
                val size = file.length()
                if (size == 0L) continue
                check(outputs.size < MAX_CANDIDATES && size <= MAX_SCAN_BYTES - total) {
                    "历史 APK 过多或过大，请先清理构建产物"
                }
                total += size
                outputs += file
            }
        }
        if (flutter) {
            collect(root.resolve("build/app/outputs/flutter-apk"))
        } else {
            fun module(dir: File) {
                val apkDir = dir.resolve("build/outputs/apk")
                if (!apkDir.isRealDirectory()) return
                collect(apkDir.resolve(mode))
                for (flavor in apkDir.children()) {
                    if (flavor.name.lowercase() in excludedFlavors || !flavor.isRealDirectory()) continue
                    collect(flavor.resolve(mode))
                }
            }
            module(root)
            for (child in root.children()) {
                if (child.name.startsWith(".") || child.name in ignored || !child.isRealDirectory()) continue
                if (child.name == "app" || child.resolve("build.gradle").isRealFile() ||
                    child.resolve("build.gradle.kts").isRealFile()) module(child)
            }
        }
        return outputs
    }

    /** AGP's sidecar is an allowlist, never a source of paths. Invalid metadata cannot
     * request an arbitrary file or silently fall back to guessing by filename. */
    private fun variants(metadata: File): Set<String> {
        val size = metadata.length()
        if (!metadata.isRealFile() || size !in 1..MAX_METADATA_BYTES) return emptySet()
        return try {
            val bytes = ByteArray(size.toInt())
            Files.newInputStream(metadata.toPath(), NOFOLLOW_LINKS).use { stream ->
                java.io.DataInputStream(stream).readFully(bytes)
                if (stream.read() != -1) return emptySet()
            }
            val json = Json.parseToJsonElement(bytes.decodeToString(throwOnInvalidSequence = true)).jsonObject
            fun JsonElement.field(key: String) =
                jsonObject[key]?.jsonPrimitive?.takeIf { it.isString }?.content
            if (json["artifactType"]?.field("type") != "APK") return emptySet()
            val variant = json.field("variantName") ?: return emptySet()
            val flavor = metadata.parentFile!!.parentFile!!.name
            val expected = if (flavor == "apk") mode else flavor + mode.replaceFirstChar { it.uppercaseChar() }
            if (variant != expected) return emptySet()
            val files = mutableSetOf<String>()
            for (element in json.getValue("elements").jsonArray) {
                val name = element.field("outputFile") ?: return emptySet()
                if (name.isBlank() || name.any { it in "/\\\u0000" }) return emptySet()
                if (element.jsonObject["filters"]?.jsonArray.orEmpty().any { filter ->
                        filter.field("filterType") != "ABI" || filter.field("value") != "arm64-v8a"
                    }) continue
                if (!files.add(name)) return emptySet()
            }
            files
        } catch (_: IllegalArgumentException) {
            emptySet()
        } catch (_: NoSuchElementException) {
            emptySet()
        }
    }

    private fun File.children(): List<File> = Files.newDirectoryStream(toPath()).use { stream ->
        val result = mutableListOf<File>()
        for (path in stream) {
            checkActive()
            check(result.size < MAX_CHILDREN) { "构建产物目录内容过多，请清理后重试" }
            result += path.toFile()
        }
        result
    }

    private fun File.isRealDirectory() = Files.isDirectory(toPath(), NOFOLLOW_LINKS) && canonicalFile == this
    private fun File.isRealFile() = Files.isRegularFile(toPath(), NOFOLLOW_LINKS) && canonicalFile == this

    private companion object {
        const val MAX_CHILDREN = 4096
        const val MAX_CANDIDATES = 128
        const val MAX_SCAN_BYTES = 4L * 1024 * 1024 * 1024
        const val MAX_METADATA_BYTES = 256L * 1024
        val ignored = setOf("build", "src", "assets", "node_modules", "gradle")
        val excludedFlavors = setOf("androidtest", "test", "debug", "release", "profile")
        val excluded = Regex("(^|[-_.])(unsigned|unaligned|androidtest)([-_.]|$)")
        val explicitVariant = Regex("-(debug|release|profile)\\.apk$")
    }
}

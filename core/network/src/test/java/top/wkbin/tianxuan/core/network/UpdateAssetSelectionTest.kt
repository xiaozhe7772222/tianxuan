package top.wkbin.tianxuan.core.network

import org.junit.Assert.*
import org.junit.Test

class UpdateAssetSelectionTest {
    private val digest = "ab".repeat(32)
    private val release = "https://example.invalid/releases"
    private val tag = "v0.37.0"
    private val name = "TianXuan-arm64-$tag.apk"

    private fun parse(assets: String, more: String = "", fallback: String = release) =
        UpdateManifestParser.parseLatest("""{"tag_name":"$tag","assets":[$assets]$more}""", "0.36.4", fallback)

    private fun asset(file: String = name, data: String = "", url: String = "https://cdn.invalid/$file") =
        """{"name":"$file","browser_download_url":"$url"$data}"""

    @Test fun githubChecksumSizeAndUrlAreBoundToOneReleaseAsset() {
        val preview = asset("preview.apk", ""","size":10,"digest":"sha256:${"ff".repeat(32)}"""")
        val selected = asset(data = ""","size":42,"digest":"sha256:$digest"""")
        val parsed = requireNotNull(parse("$preview,$selected"))
        assertEquals("https://cdn.invalid/$name", parsed.apkDownloadUrl)
        assertEquals(digest, parsed.apkSha256)
        assertEquals(42L, parsed.apkSizeBytes)
        assertNull(parsed.apkVersionCode)
    }

    @Test fun distributedManifestSupportsNoApkSuffixAndMatchingDoubleDigest() {
        val data = ""","sha256":"${digest.uppercase()}","digest":"sha256:$digest","size":42"""
        val parsed = requireNotNull(parse(asset(data = data, url = "https://dist.invalid/apk/0.37.0"),
            ""","versionCode":53"""))
        assertEquals("https://dist.invalid/apk/0.37.0", parsed.apkDownloadUrl)
        assertEquals(digest, parsed.apkSha256)
        assertEquals(53L, parsed.apkVersionCode)
    }

    @Test fun malformedMetadataDoesNotBecomeAnUncheckedDownload() {
        assertNull(parse(asset(data = ""","size":"NaN"""")))
        assertNull(parse(asset(data = ""","size":0""")))
        assertNull(parse(asset(data = ""","size":${MAX_UPDATE_BYTES + 1}""")))
        assertNull(parse(asset(data = ""","digest":"sha1:unknown"""")))
        assertNull(parse(asset(data = ""","sha256":"$digest","digest":"sha256:${"ff".repeat(32)}"""")))
        assertNull(parse(asset(), ""","versionCode":-5"""))
        assertNull(UpdateManifestParser.parseLatest("""{"tag_name":"$tag","assets":{}}""", "0.36.4", release))
    }

    @Test fun ambiguousAndExplicitlyUnsignedAssetsRequireManualReview() {
        assertNull(parse(asset("a.apk") + "," + asset("b.apk"))?.apkDownloadUrl)
        assertNull(parse(asset("unsigned.apk"))?.apkDownloadUrl)
        assertNull(parse(asset() + "," + asset())?.apkDownloadUrl)
    }

    @Test fun invalidUrlDoesNotSuppressLaterValidCandidate() {
        val ignored = asset(url = "http://example.invalid/a.apk")
        val selected = asset("public.apk", url = "https://cdn.invalid/public.apk")
        val parsed = requireNotNull(parse("null, 123, {}, $ignored, $selected"))
        assertEquals("https://cdn.invalid/public.apk", parsed.apkDownloadUrl)
    }

    @Test fun unsafeReleaseUrlsCannotLaunchIntents() {
        val parsed = requireNotNull(parse(asset(url = "http://example.invalid/a.apk"),
            ""","html_url":"intent://untrusted"""", "javascript:untrusted"))
        assertNull(parsed.apkDownloadUrl)
        assertEquals(AppUpdateManager.RELEASES_URL, parsed.releaseUrl)
        assertFalse(validUpdateUrl("https://user:pass@example.invalid"))
        assertFalse(validUpdateUrl("https://"))
        assertFalse(validUpdateUrl("https://example.invalid/a\nb"))
        assertTrue(validUpdateUrl("https://example.invalid:9443/file?download=1"))
    }

    @Test fun releaseNotesMustMatchTheRequestedVersion() {
        val body = """{"tag_name":"$tag","body":"notes"}"""
        assertEquals("notes", UpdateManifestParser.parseTagNotes(body, tag))
        assertNull(UpdateManifestParser.parseTagNotes(body, "v0.36.4"))
        assertNull(UpdateManifestParser.parseTagNotes("""{"body":"other"}""", tag))
    }
}

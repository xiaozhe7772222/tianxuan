package top.wkbin.tianxuan.flutter

import org.junit.Assert.*
import org.junit.Test
import top.wkbin.tianxuan.core.model.DistributionTransfer
import top.wkbin.tianxuan.core.model.InstalledDistro
import top.wkbin.tianxuan.core.model.RuntimeState
import top.wkbin.tianxuan.core.model.TransferPhase

class BrowserProjectionTest {
    private val args = mapOf("v" to 1, "view" to 22, "active" to 3)

    @Test fun exactMethodsAndVersionOnly() {
        listOf("back", "forward", "refresh", "newTab", "closeTab", "inspectHome").forEach {
            assertEquals(it, BrowserCommand.parse(it, args).action)
        }
        assertEquals(4, BrowserCommand.parse("selectTab", args + ("target" to 4)).target)
        assertEquals("refreshPermissions", BrowserCommand.parse("refreshPermissions", mapOf("v" to 1)).action)
        assertEquals("https://demo.invalid", BrowserCommand.parse("open", args + ("url" to "demo.invalid")).url)
        listOf(
            "debugAttach", "networkDetail", "evaluate", "screenshot", "setPermission", "switchDistro",
            "refreshPermissions", "open", "selectTab", "unknown",
        ).forEach { method -> assertThrows(BrowserRejected::class.java) { BrowserCommand.parse(method, args) } }
        listOf(null, args + ("v" to 2), args + ("view" to -1), args + ("active" to 0),
            args + ("active" to 3L), args + ("extra" to null),
        ).forEach { bad -> assertThrows(BrowserRejected::class.java) { BrowserCommand.parse("back", bad) } }
    }

    @Test fun oneWayAddressesHaveNoCredentialsOrSpecialSchemes() {
        listOf(
            "https://example.invalid:443/path?q=x#tab", "http://localhost:9876/中文", "about:blank",
            "https://[::1]:1234/", "https://example.invalid/credit%20memo",
        ).forEach { assertEquals(it, BrowserAddress.navigation(it)) }
        assertEquals("https://example.invalid", BrowserAddress.navigation("  example.invalid  "))
        listOf(
            "file:///tmp/x", "javascript:alert(0)", "data:text/html,test", "intent://login",
            "content://provider", "about:config", "http:example.invalid", "https://", "//example.invalid",
            "https://user:pass@example.invalid", "https://@example.invalid", "https://example.invalid%40host",
            "https://example.invalid\n", "https://bad\\@host", "https://example.invalid:0",
            "https://example.invalid:65536", "https://example.invalid\u202e/abc", "a".repeat(4097),
        ).forEach { assertNull(it, BrowserAddress.navigation(it)) }
    }

    @Test fun originDoesNotReturnURLEvidence() {
        assertEquals("https://host.invalid:443",
            BrowserAddress.origin("HTTPS://Host.INVALID:443/private?token=SECRET#value"))
        listOf("data:text,secret", "file:///path/secret", "https://user:pass@host.invalid",
            "https://example.invalid@host.invalid", "raw title", null).forEach { assertNull(BrowserAddress.origin(it)) }
    }

    @Test fun stateIsCatalogOnlyAndNeverExposesStatusOrError() {
        val event = environmentEvent(
            RuntimeState.Error(IllegalStateException("SECRET throwable")),
            listOf(
                InstalledDistro("alpine", "SECRET title", 987L, statusText = "SECRET marker", packageManager = "apk"),
                InstalledDistro("SECRET id", "SECRET display", -1L, isActive = true, packageManager = "SECRET manager"),
            ),
            "AlPiNe",
            "SECRET mode",
            AccessReading(notifications = true, overlay = false),
        )
        assertFalse(event.toString().contains("SECRET"))
        assertEquals("error", event["phase"])
        assertEquals(true, event["notifications"])
        assertEquals(false, event["overlay"])
        assertNull(event["batteryExempt"])
        assertNull(event["mode"])
        val list = event["distros"] as List<*>
        val alpine = list[0] as Map<*, *>
        val unknown = list[1] as Map<*, *>
        assertEquals("Alpine Linux", alpine["name"])
        assertEquals(987L, alpine["bytes"])
        assertEquals(true, alpine["active"])
        assertEquals(false, unknown["active"])
        assertNull(unknown["bytes"])
        assertNull(unknown["manager"])
    }

    @Test fun progressIsMeasuredDownloadOnly() {
        fun state(phase: TransferPhase, downloaded: Long, total: Long?) = environmentEvent(
            RuntimeState.Initializing("SECRET", .91f, "SECRET", DistributionTransfer("SECRET", phase, downloaded, total)),
            emptyList(), "ubuntu", "PROOT", AccessReading(),
        ).also { assertFalse(it.toString().contains("SECRET")) }
        assertEquals(2, state(TransferPhase.DOWNLOADING, 2L, 85L)["downloadPercent"])
        assertNull(state(TransferPhase.DOWNLOADING, 2L, null)["downloadPercent"])
        assertNull(state(TransferPhase.DOWNLOADING, 86L, 85L)["downloadPercent"])
        assertNull(state(TransferPhase.EXTRACTING, 85L, 85L)["downloadPercent"])
    }
}

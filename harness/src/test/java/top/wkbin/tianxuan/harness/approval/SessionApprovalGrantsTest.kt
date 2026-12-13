package top.wkbin.tianxuan.harness.approval

import kotlinx.serialization.json.Json
import kotlinx.serialization.json.jsonObject
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import top.wkbin.tianxuan.harness.ApprovalDecision
import top.wkbin.tianxuan.harness.ApprovalPolicyEngine
import top.wkbin.tianxuan.harness.HarnessPathResolver
import top.wkbin.tianxuan.harness.HarnessTool
import top.wkbin.tianxuan.harness.ToolCall

/** 只构造调用数据；不启动进程、宿主或 MCP。 */
class SessionApprovalGrantsTest {
    private val grants = SessionApprovalGrants()
    private val policy = ApprovalPolicyEngine(HarnessPathResolver())
    private val workspace = "/workspace/notes"

    private fun write(path: String = "notes/a.txt", text: String = "draft") =
        ToolCall("call", 1L, HarnessTool.WRITE, Json.parseToJsonElement(
            """{"path":"$path","content":"$text"}"""
        ).jsonObject)

    private fun request(call: ToolCall, risk: String = "normal") =
        policy.createRequest("s1", call, workspace, ApprovalDecision(true, risk))

    private fun allowed(call: ToolCall, risk: String = "normal") =
        grants.isGranted("s1", workspace, call, risk)

    @Test fun onlyExactRequestInSameSessionWorkspaceAndToolMatches() {
        val call = write()
        grants.grant(request(call))
        assertTrue(allowed(call.copy(id = "next")))
        assertFalse(grants.isGranted("other", workspace, call, "normal"))
        assertFalse(grants.isGranted("s1", "/workspace/drafts", call, "normal"))
        assertFalse(allowed(call.copy(tool = HarnessTool.EDIT)))
        assertFalse(allowed(call.copy(tool = HarnessTool.MCP, rawToolName = "write")))
        assertFalse(allowed(call.copy(rawToolName = "renamed")))
        assertFalse(allowed(call, "high"))
        assertFalse(allowed(call, "unknown"))
    }

    @Test fun noImplicitApprovalForSiblingChildOrChangedContent() {
        grants.grant(request(write()))
        assertFalse(allowed(write("notes/b.txt")))
        assertFalse(allowed(write("notes/sub/a.txt")))
        assertFalse(allowed(write("notes/a.txt", "revised")))
    }

    @Test fun absoluteRootAndWorkspaceAreNotEquivalent() {
        grants.grant(request(write("/sdcard")))
        assertFalse(allowed(write("report.md")))
        assertFalse(allowed(write("/sdcard/other.bin")))
    }

    @Test fun noImplicitApprovalFromCommandPrefixOrEnvironment() {
        fun command(text: String) = ToolCall("call", 1L, HarnessTool.BASE,
            Json.parseToJsonElement("""{"command":"$text"}""").jsonObject)
        val original = command("example render notes")
        grants.grant(request(original))
        assertTrue(allowed(original))
        assertFalse(allowed(command("example render draft")))
        assertFalse(allowed(command("FORMAT=text example render notes")))
        assertFalse(allowed(original.copy(tool = HarnessTool.PROCESS)))
    }

    @Test fun everyMcpShapeAndHostRequestIsSingleUseEvenWithNormalRisk() {
        for (name in listOf("mcp", "mcp__notes__view", "mcp__notes__view__abcd", "use_capability", "host", "future")) {
            val call = write().copy(tool = if (name == "host") HarnessTool.HOST else HarnessTool.MCP, rawToolName = name)
            val request = request(call)
            assertFalse(SessionApprovalGrants.canRemember(request))
            grants.grant(request)
            assertFalse(allowed(call))
        }
    }

    @Test fun failClosedOnUnknownRiskMissingBindingAndStaleRequests() {
        val call = write()
        val original = request(call)
        for (risk in listOf("", "high", " CRITICAL ", "unknown")) {
            val bad = request(call, risk)
            assertFalse(SessionApprovalGrants.canRemember(bad))
            grants.grant(bad)
            assertFalse(allowed(call, risk))
        }
        for (bad in listOf(original.copy(workspace = " "), original.copy(sessionId = ""),
            original.copy(argsHash = ""), original.copy(status = "rejected"))) {
            assertFalse(SessionApprovalGrants.canRemember(bad))
            grants.grant(bad)
        }
        grants.grant(original.copy(argumentsJson = "malformed"))
        grants.grant(original.copy(expiresAt = 1L))
        assertFalse(allowed(call))
    }

    @Test fun refreshIsBoundedTo64EntriesPerSession() {
        for (index in 1..64) grants.grant(request(write("file-$index")))
        grants.grant(request(write("file-1")))
        grants.grant(request(write("file-65")))
        assertTrue(allowed(write("file-1")))
        assertFalse(allowed(write("file-2")))
        assertTrue(allowed(write("file-65")))
    }

    @Test fun revocationAndProcessRestartForgetApproval() {
        val call = write()
        grants.grant(request(call))
        assertTrue(allowed(call))
        assertFalse(SessionApprovalGrants().isGranted("s1", workspace, call, "normal"))
        grants.revokeSession("s1")
        assertFalse(allowed(call))
    }
}

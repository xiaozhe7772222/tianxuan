package top.wkbin.tianxuan.harness.approval

import android.content.Context
import androidx.room.Room
import androidx.test.core.app.ApplicationProvider
import java.io.File
import java.lang.reflect.Proxy
import kotlinx.coroutines.runBlocking
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.jsonObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import top.wkbin.tianxuan.core.database.AgentApprovalRepository
import top.wkbin.tianxuan.core.database.AppDatabase
import top.wkbin.tianxuan.core.database.HarnessSessionEntity
import top.wkbin.tianxuan.core.database.RoomHarnessSessionRepository
import top.wkbin.tianxuan.core.model.ApprovalMode
import top.wkbin.tianxuan.core.model.RunMode
import top.wkbin.tianxuan.core.network.FileDownloader
import top.wkbin.tianxuan.core.security.SecretRedactor
import top.wkbin.tianxuan.harness.ApprovalPolicyEngine
import top.wkbin.tianxuan.harness.HarnessPathResolver
import top.wkbin.tianxuan.harness.HarnessTool
import top.wkbin.tianxuan.harness.ToolCall
import top.wkbin.tianxuan.harness.ToolExecutor
import top.wkbin.tianxuan.harness.WorkspaceFileAccess
import top.wkbin.tianxuan.runtime.LinuxRuntime

/** Real Room + approval policy + executor; writes can only target a temporary test folder. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class SessionApprovalExecutionTest {
    @get:Rule val folder = TemporaryFolder()

    private inline fun <reified T> unusedPort(): T = Proxy.newProxyInstance(
        T::class.java.classLoader, arrayOf(T::class.java),
    ) { _, method, _ -> error("Unexpected external call: " + method.name) } as T

    @Test fun changingWorkspaceOrEnteringPlanOrBackgroundRechecksPermission() = runBlocking {
        val context = ApplicationProvider.getApplicationContext<Context>()
        val db = Room.inMemoryDatabaseBuilder(context, AppDatabase::class.java).allowMainThreadQueries().build()
        try {
            val session = HarnessSessionEntity(
                id = "fixture", title = "notes", createdAt = 1L, updatedAt = 1L, modelId = null,
                workspace = "/workspace/a", approvalMode = ApprovalMode.REQUEST.id,
            )
            val sessions = db.harnessSessionDao()
            val approvals = AgentApprovalRepository(db.agentApprovalDao())
            val grants = SessionApprovalGrants()
            val paths = HarnessPathResolver()
            val policy = ApprovalPolicyEngine(paths)
            val executor = ToolExecutor(
                WorkspaceFileAccess(folder.root), unusedPort<LinuxRuntime>(), paths,
                policy, SecretRedactor(), unusedPort<FileDownloader>(), approvalRepository = approvals,
                sessionDao = RoomHarnessSessionRepository(sessions), sessionApprovalGrants = grants,
            )
            val call = ToolCall("fixture", 1L, HarnessTool.WRITE,
                Json.parseToJsonElement("""{"path":"notes.txt","content":"hello"}""").jsonObject)
            val decision = policy.decide(ApprovalMode.REQUEST, call.tool, call.args, session.workspace)
            assertTrue(decision.required)
            grants.grant(policy.createRequest(session.id, call, session.workspace, decision))
            val file = File(folder.root, "a/notes.txt")

            sessions.upsert(session.copy(runMode = RunMode.PLAN.id))
            val plan = executor.execute(call, session.id, session.workspace)
            assertFalse(plan.success)
            assertTrue(plan.output.contains("PLAN"))
            sessions.upsert(session)
            assertTrue(executor.execute(call, session.id, session.workspace, allowApprovalRequest = false).approvalDeferred)
            assertFalse(file.exists())
            assertTrue(approvals.pendingNow(session.id).isEmpty())

            // Even a caller that retained the previous path must check the session's current workspace.
            sessions.upsert(session.copy(workspace = "/workspace/b"))
            assertTrue(executor.execute(call.copy(id = "stale"), session.id, session.workspace).awaitingApproval)
            assertTrue(executor.execute(call.copy(id = "moved"), session.id, "/workspace/b").awaitingApproval)
            assertFalse(File(folder.root, "b/notes.txt").exists())
            assertFalse(file.exists())
            assertEquals(2, approvals.pendingNow(session.id).size)

            sessions.upsert(session)
            val matching = executor.execute(call.copy(id = "repeat"), session.id, session.workspace)
            assertTrue(matching.output, matching.success)
            assertEquals("hello", file.readText())
        } finally {
            db.close()
        }
    }
}

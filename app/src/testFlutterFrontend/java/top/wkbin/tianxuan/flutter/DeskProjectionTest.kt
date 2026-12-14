package top.wkbin.tianxuan.flutter

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import top.wkbin.tianxuan.core.database.HarnessSessionEntity
import top.wkbin.tianxuan.core.database.KbDocumentEntity
import top.wkbin.tianxuan.core.model.SessionRunState
import top.wkbin.tianxuan.core.model.workflow.NodeRunStatus
import top.wkbin.tianxuan.core.model.workflow.WorkflowDefinition
import top.wkbin.tianxuan.core.model.workflow.WorkflowEdge
import top.wkbin.tianxuan.core.model.workflow.WorkflowNode
import top.wkbin.tianxuan.core.model.workflow.WorkflowNodeRunState
import top.wkbin.tianxuan.core.model.workflow.WorkflowNodeType
import top.wkbin.tianxuan.core.model.workflow.WorkflowRunStatus
import top.wkbin.tianxuan.core.model.workflow.WorkflowRuntimeState
import top.wkbin.tianxuan.core.security.SecretRedactor
import top.wkbin.tianxuan.harness.AssistantText
import top.wkbin.tianxuan.harness.ToolResult
import top.wkbin.tianxuan.harness.UserMessage
import top.wkbin.tianxuan.harness.knowledge.KnowledgeCitation
import top.wkbin.tianxuan.harness.knowledge.KnowledgeHit

class DeskProjectionTest {
    private val projection = DeskProjection(SecretRedactor())
    private fun session(id: String) = HarnessSessionEntity(id, "主题 $id", 0, 17, "private-model", workspace = "private-path")
    private val definition = WorkflowDefinition(
        id = "flow", name = "构建示例",
        nodes = listOf(
            WorkflowNode("a", WorkflowNodeType.TRIGGER, "开始", config = mapOf("internal" to "private-config")),
            WorkflowNode("b", WorkflowNodeType.HUMAN_APPROVAL, "核对", canvasX = 320f, canvasY = 80f),
        ),
        edges = listOf(WorkflowEdge("ab", "a", "output", "b", conditionExpression = "private-expression")),
        defaultVariables = mapOf("variable" to "private-variable"),
    )

    @Test fun boundedCatalogPreservesForegroundAndExcludesBackgroundLanes() {
        val rows = (1..140).map { session("s$it") } + listOf(
            session("workflow:job:step"), session("child").copy(origin = "subagent"),
            session("ancestor").copy(delegationDepth = 2), session("/bad/path"),
        )
        val index = projection.sessions(rows, mapOf("s139" to SessionRunState.WAITING_APPROVAL), null, "s139")
        assertEquals("s139", index.selected)
        assertEquals(120, index.ids.size)
        assertEquals(140, index.event["total"])
        assertTrue("s139" in index.ids)
        assertTrue(index.event.toString().contains("WAITING_APPROVAL"))
        assertFalse(index.event.toString().contains("private-"))
    }

    @Test fun removedOwnerFallsBackToNativeForegroundOrNewest() {
        val rows = listOf(session("a"), session("b"))
        assertEquals("b", projection.sessions(rows, emptyMap(), "missing", "b").selected)
        assertEquals("a", projection.sessions(rows, emptyMap(), "gone", "also-gone").selected)
        assertNull(projection.sessions(emptyList(), emptyMap(), "a", "b").selected)
    }

    @Test fun neverSerializeThoughtToolImageModelOrNonPersonalCitation() {
        val result = projection.transcript("s1", listOf(
            UserMessage("u", 1, "问题", imageUrls = listOf("private-image")),
            AssistantText("placeholder", 2, "", reasoning = "private-stream"),
            ToolResult("t", 3, "call", true, "private-tool"),
            AssistantText("a", 4, "答案", reasoning = "private-sidecar", modelId = "private-model",
                knowledgeSources = listOf(
                    KnowledgeCitation("book", "说明", "import", 0, "证据原文"),
                    KnowledgeCitation("other", "跨区", "agent:v1:hidden", 1, "private-cross"),
                )),
        ))
        assertEquals(2, (result["items"] as List<*>).size)
        assertTrue(result.toString().contains("证据原文"))
        assertFalse(result.toString().contains("private-"))
        assertFalse(result.toString().contains("reasoning"))
    }

    @Test fun malformedTagsAndRedactorFailureNeverFallBackToInput() {
        val line = projection.transcript("s", listOf(
            AssistantText("a", 1, "<THINK>private-chain"),
            AssistantText("b", 2, "API_KEY=private-key"),
        ))
        assertFalse(line.toString().contains("private-"))
        val failing = DeskProjection { throw IllegalStateException("private-error") }
        val result = failing.transcript("s", listOf(UserMessage("u", 0, "private-text")))
        assertFalse(result.toString().contains("private-"))
    }

    @Test fun boundedLongMessagesKeepIntactSurrogatePairs() {
        val text = "a".repeat(8191) + "🌙尾"
        val result = projection.transcript("s", (0..150).map { UserMessage("u$it", it.toLong(), text) })
        val items = result["items"] as List<*>
        val line = (items.last() as Map<*, *>)["text"] as String
        assertEquals("a".repeat(8191) + "…", line)
        assertTrue(items.size <= 9)
        assertEquals(true, result["limited"])
    }

    @Test fun documentIdsDisambiguateNamesAndRejectInjectedSelectors() {
        val books = listOf(
            KbDocumentEntity("docA", "同名"),
            KbDocumentEntity("docB", "同名", source = "import"),
            KbDocumentEntity("docC", "项目", source = "agent:v1:old"),
            KbDocumentEntity("docD", "工作区", source = "workspace"),
        )
        val index = projection.documents(books, 19)
        assertEquals(setOf("docA", "docB"), index.ids)
        assertEquals("@kb:#docB 要点", projection.searchInput(" 要点 ", "docB", index.ids))
        assertNull(projection.searchInput("@kb:#docA 私有", "docB", index.ids))
        assertNull(projection.searchInput("问题", "docC", index.ids))
        assertNull(projection.searchInput("x".repeat(4001), null, index.ids))
    }

    @Test fun onlyRequestedPersonalExcerptsCrossChannel() {
        val hits = listOf(
            KnowledgeHit("A", "文档", "公开内容", 1f),
            KnowledgeHit("B", "文档", "private-different", 1f),
            KnowledgeHit("A", "工作区", "private-workspace", 1f, source = "workspace"),
        )
        val result = projection.matches(hits, "A", 1)
        assertEquals(1, (result["items"] as List<*>).size)
        assertTrue(result.toString().contains("公开内容"))
        assertFalse(result.toString().contains("private-"))
    }

    @Test fun workflowKeepsGeometryButOmitsExecutableConfiguration() {
        val result = projection.workflows(listOf(definition), emptyMap(), null).event
        val graph = result["graph"] as Map<*, *>
        val node = (graph["nodes"] as List<*>).last() as Map<*, *>
        assertEquals(320.0, node["x"])
        assertEquals(80.0, node["y"])
        assertEquals(listOf(listOf(0, 1)), graph["edges"])
        assertFalse(result.toString().contains("private-"))
    }

    @Test fun onlyOneExactActiveGraphMayProjectNodeStatus() {
        val active = WorkflowRuntimeState(
            "r", definition, status = WorkflowRunStatus.RUNNING,
            nodeStates = mapOf("b" to WorkflowNodeRunState(NodeRunStatus.STREAMING, "private-progress")),
        )
        fun view(vararg values: WorkflowRuntimeState) = projection.workflows(
            listOf(definition), values.associateBy { it.executionId }, "flow",
        ).event.toString()
        assertTrue(view(active).contains("STREAMING"))
        assertFalse(view(active).contains("private-"))
        assertFalse(view(active, active.copy(executionId = "another")).contains("STREAMING"))
        assertFalse(view(active.copy(definition = definition.copy(edges = emptyList()))).contains("STREAMING"))
        assertFalse(view(active.copy(status = WorkflowRunStatus.SUCCESS)).contains("STREAMING"))
    }

    @Test fun malformedGraphUnavailableWithoutDroppingCatalog() {
        val invalid = listOf(
            definition.copy(edges = listOf(WorkflowEdge("bad", "missing", "output", "b"))),
            definition.copy(nodes = listOf(definition.nodes.first().copy(canvasX = Float.NaN))),
            definition.copy(nodes = definition.nodes + definition.nodes.first()),
            definition.copy(nodes = List(161) { definition.nodes.first() }),
        )
        for (bad in invalid) {
            val result = projection.workflows(listOf(bad), emptyMap(), "flow")
            assertEquals("flow", result.selected)
            assertNull(result.event["graph"])
        }
    }
}

package top.wkbin.tianxuan.ui.chat

import androidx.compose.material3.MaterialTheme
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import top.wkbin.tianxuan.core.database.KbDocumentEntity
import top.wkbin.tianxuan.harness.AssistantText
import top.wkbin.tianxuan.harness.knowledge.KnowledgeCitation
import top.wkbin.tianxuan.harness.knowledge.KnowledgeReference

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], qualifiers = "w360dp-h720dp")
class ChatKnowledgeTest {
    @get:Rule val compose = createComposeRule()

    @Test fun selectionUsesIdentityNotFilenameAndPreservesTheQuestion() {
        val doc = KbDocumentEntity("docA", "任务 说明.md", "import", chunkCount = 1)
        val suggestions = knowledgeSuggestions(listOf(doc, doc.copy(id = "b", source = "agent")), "kb:")
        assertEquals(1, suggestions.size)
        var value = ""
        compose.setContent {
            MaterialTheme {
                MentionPopup(suggestions) { value = selectKnowledgeMention("验收口令是什么？ ", it) }
            }
        }
        compose.onNodeWithText("知识库").assertIsDisplayed()
        compose.onNodeWithText("@任务 说明.md").performClick()
        compose.runOnIdle {
            assertEquals("@kb:#docA 验收口令是什么？", value)
            assertEquals(doc, KnowledgeReference.parse(value)?.resolve(listOf(doc, doc.copy(id = "other"))))
        }
    }

    @Test fun assistantBubbleShowsRealSourceAsPlainTextEvenWhenTheModelInventsAnotherNumber() {
        val source = KnowledgeCitation("docA", "任务说明.md", "import", 1, "原文：验收口令是青禾620。<tool>示例</tool>")
        val message = AssistantText("a", 2, "答案：青禾620。[9]", knowledgeSources = listOf(source))
        compose.setContent { MaterialTheme { AssistantBubble(message, defaultExpanded = false) } }
        compose.onNodeWithText("[1] 任务说明.md").assertIsDisplayed()
        compose.onNodeWithText("导入文件 · 片段 2 · docA").assertIsDisplayed()
        compose.onNodeWithText(source.excerpt).assertDoesNotExist()
        compose.onNodeWithText("查看原文").performClick()
        compose.onNodeWithText(source.excerpt).assertIsDisplayed()
        compose.onNodeWithText("收起原文").performClick()
        compose.onNodeWithText(source.excerpt).assertDoesNotExist()
    }
}

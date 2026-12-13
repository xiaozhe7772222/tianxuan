package top.wkbin.tianxuan.ui.knowledge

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
import top.wkbin.tianxuan.harness.knowledge.KnowledgeHit

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], qualifiers = "w360dp-h720dp")
class KnowledgeScreenTest {
    @get:Rule val compose = createComposeRule()

    @Test fun pickerAndPasteAreSeparateLocalActions() {
        var picked = 0
        var pasted = 0
        compose.setContent {
            MaterialTheme { ImportCard(false, { picked++ }, { pasted++ }) }
        }
        compose.onNodeWithText("导入文件").assertIsDisplayed().performClick()
        compose.runOnIdle { assertEquals(1, picked); assertEquals(0, pasted) }
        compose.onNodeWithText("粘贴文本").assertIsDisplayed().performClick()
        compose.runOnIdle { assertEquals(1, picked); assertEquals(1, pasted) }
    }

    @Test fun localHitHasAnExpandableOriginalAndOneBasedSource() {
        val hit = KnowledgeHit("doc", "手册.md", "原文甲\n原文乙\n原文丙\n原文丁\n原文戊", 1f, 4)
        compose.setContent { MaterialTheme { HitCard(hit) } }
        compose.onNodeWithText("手册.md · 片段 5").assertIsDisplayed()
        compose.onNodeWithText("展开原文").performClick()
        compose.onNodeWithText(hit.text).assertIsDisplayed()
        compose.onNodeWithText("收起").performClick()
        compose.onNodeWithText("展开原文").assertIsDisplayed()
    }
}

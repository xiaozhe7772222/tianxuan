package top.wkbin.tianxuan.harness.prompt

import android.content.Context
import androidx.test.core.app.ApplicationProvider
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import top.wkbin.tianxuan.core.common.astronomy.BeiDou
import top.wkbin.tianxuan.core.common.astronomy.Enclosure
import top.wkbin.tianxuan.core.common.astronomy.Mansion
import top.wkbin.tianxuan.core.common.astronomy.Quadrant
import top.wkbin.tianxuan.harness.R

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class PromptAssetLoaderTest {
    private lateinit var loader: PromptAssetLoader

    @Before
    fun setUp() {
        loader = PromptAssetLoader(ApplicationProvider.getApplicationContext<Context>())
    }

    @Test
    fun allPromptAssetsCanBeOpened() {
        val paths = listMarkdowns("prompts")
        assertTrue(paths.isNotEmpty())
        paths.forEach { path -> assertTrue("blank: $path", loader.read(path).isNotBlank()) }
    }

    @Test
    fun shortPromptsAreAvailableAsStringResources() {
        val context = ApplicationProvider.getApplicationContext<Context>()
        val ids = listOf(
            R.string.harness_prompt_tool_call_disabled,
            R.string.harness_prompt_subagent_none,
            R.string.harness_prompt_subagent_lane_system,
            R.string.harness_prompt_subagent_trigger_manual,
            R.string.harness_prompt_privilege_unavailable,
            R.string.harness_prompt_privilege_proot,
        )
        ids.forEach { id -> assertTrue(context.getString(id).isNotBlank()) }
    }

    @Test
    fun requiredVariablesAreRendered() {
        val rendered = loader.render(
            "prompts/workspace_context.md",
            mapOf(
                "WORKSPACE_PATH" to "/workspace/demo",
                "DISTRO_NAME" to "Debian",
                "TYPE_GUIDANCE" to "general",
            ),
        )
        assertTrue(rendered.contains("/workspace/demo"))
        assertFalse(rendered.contains("{{"))
    }

    @Test
    fun allKnownAssetVariablesCanBeRendered() {
        val variables = mapOf(
            "CHAR_NAME" to "天玄智枢",
            "DISTRO_NAME" to "Debian",
            "PKG_MANAGER" to "apt-get install",
            "ACTIVE_SKILLS" to "",
            "TRIGGER_POLICY" to "manual",
            "DEPARTMENT_INDEX" to "- department=\"engineering\"：工程研发 / Engineering（启用 59）",
            "MARKER_TEXT" to "README.md",
            "WORKSPACE_PATH" to "/workspace/demo",
            "TYPE_GUIDANCE" to "general",
            "ROLE_NAME" to "Assistant",
            "ROLE_ID" to "assistant",
            "TASK_NAME" to "test",
            "WORKSPACE_LINE" to "工作区：/workspace/demo",
            "ROLE_PROMPT" to "be precise",
            "TASK_PROMPT" to "run tests",
            "WRITE_LINE" to "限定写入范围：app/src/ui",
            "FACTS_PACK" to "## 父级上下文事实包\n- 测试事实",
        )
        listMarkdowns("prompts").forEach { path ->
            val rendered = loader.render(path, variables)
            assertFalse("Unresolved variable in $path", rendered.contains(Regex("""\{\{[A-Z]""")))
        }
    }

    @Test
    fun defaultVoicePreservesTheChosenIdentityEnvironmentAndSkillCatalog() {
        val variables = mapOf(
            "CHAR_NAME" to "问舟",
            "DISTRO_NAME" to "Test Distro",
            "PKG_MANAGER" to "test-package-manager",
            "ACTIVE_SKILLS" to "Example skill catalog",
        )
        val core = loader.render("prompts/system/core.md", variables)

        variables.values.forEach { value ->
            assertEquals("Expected one rendered instance of $value", 1, core.split(value).size - 1)
        }
        assertFalse(core.contains("{{"))
        assertTrue(core.contains("北斗指路，落笔有据"))
        assertTrue(core.contains("没有证据的结论标为未验证"))
        assertTrue(core.contains("高风险操作前征得用户确认"))
    }

    @Test
    fun builtInAndOnDemandStarMapsAgreeWithTheNavigationAndDiagnosticModel() {
        val core = loader.read("prompts/system/core.md")
        val stars = checkNotNull(PromptRouter(loader).loadRule("astronomy"))

        // Match data cells, not prose: a star mentioned in an example must not mask a missing row.
        val gates = core.lineSequence().filter { it.startsWith("| ") }.drop(1)
            .map { it.split('|')[1].trim() to it.split('|')[2].trim() }.toList()
        assertEquals(BeiDou.entries.map { it.starName to it.gateName }, gates)
        BeiDou.entries.forEach { gate ->
            val row = "| ${gate.order} | ${gate.starName} | ${gate.bayer} | ${gate.alias} | " +
                "${gate.part.label} | ${gate.gateName} | `${gate.gateKey}` |"
            assertTrue("Missing gate: ${gate.subtitle}", stars.contains(row))
            assertFalse("A gate is not a mansion", core.contains("${gate.starName}宿"))
        }
        Quadrant.entries.forEach { quadrant ->
            val row = core.lineSequence().single { it.contains("${quadrant.label}七宿") }
            val labels = row.substringAfter('：').split('、').map { it.substringBefore('·') }
            assertEquals(quadrant.label, quadrant.mansions.map { it.starName }, labels)
        }
        Mansion.entries.forEach { mansion ->
            val row = stars.lineSequence().single { it.startsWith("| ${mansion.fullName} |") }
            assertTrue(mansion.reference, row.contains("| `${mansion.component}` | ${mansion.metric} |"))
        }
        Enclosure.entries.forEach { layer ->
            assertTrue(layer.display, stars.contains("| ${layer.label} | ${layer.memoryLayer} |"))
        }
    }

    @Test
    fun subagentGuidanceUsesOnlyTheConstantDepartmentIndex() {
        val rendered = loader.render(
            "prompts/subagent_guidance.md",
            mapOf(
                "TRIGGER_POLICY" to "manual",
                "DEPARTMENT_INDEX" to "- department=\"engineering\"：工程研发 / Engineering（启用 59）",
            ),
        )

        assertTrue(rendered.contains("department + agentQuery"))
        assertTrue(rendered.contains("启用 59"))
        assertFalse(rendered.contains("agency_engineering_frontend_developer"))
        assertFalse(rendered.contains("Frontend Developer"))
    }

    /** 递归列出 assets 下指定目录中的全部 .md 文件（含子目录如 system/）。 */
    private fun listMarkdowns(assetPath: String): List<String> {
        val context = ApplicationProvider.getApplicationContext<Context>()
        val children = context.assets.list(assetPath).orEmpty().toList()
        return children.flatMap { child ->
            val full = if (assetPath.isEmpty()) child else "$assetPath/$child"
            if (child.endsWith(".md")) listOf(full) else listMarkdowns(full)
        }
    }

    @Test
    fun permissionTemplatesNeverPromiseEveryActionOrStandingAuthorization() {
        for (mode in listOf("root", "shizuku")) {
            val template = loader.read("prompts/privilege_$mode.md")
            assertFalse(template.contains("全部动作"))
            assertFalse(template.contains("免审批"))
            assertTrue(template.contains("不是对每项操作的授权"))
        }
        assertFalse(loader.read("prompts/system/security.md").contains("无需确认"))
    }

    @Test
    fun missingBatteryReadingDoesNotPretendTheDeviceIsFullyCharged() {
        assertEquals("N/A", PromptVariableResolver.formatBatteryLevel(-1, -1))
        assertEquals("N/A", PromptVariableResolver.formatBatteryLevel(10, 0))
        assertEquals("N/A", PromptVariableResolver.formatBatteryLevel(110, 100))
        assertEquals("0%", PromptVariableResolver.formatBatteryLevel(0, 100))
        assertEquals("50%", PromptVariableResolver.formatBatteryLevel(1, 2))
        assertEquals("100%", PromptVariableResolver.formatBatteryLevel(Int.MAX_VALUE, Int.MAX_VALUE))
    }

    @Test
    fun missingVariableFailsImmediately() {
        val error = assertThrows(IllegalStateException::class.java) {
            loader.renderTemplate("test.md", "hello {{NAME}}", emptyMap())
        }
        assertTrue(error.message.orEmpty().contains("NAME"))
    }
}

package top.wkbin.tianxuan.harness

import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.runBlocking
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import top.wkbin.tianxuan.core.database.AgentSkillDao
import top.wkbin.tianxuan.core.database.AgentSkillEntity
import top.wkbin.tianxuan.core.database.AgentSkillRepository
import top.wkbin.tianxuan.harness.skill.SkillFilesystemProvider
import top.wkbin.tianxuan.harness.skill.SkillRegistry

/** load_skill 工具契约（借鉴 OpenMinis 的按需技能加载）。 */
class LoadSkillToolContractTest {

    @Test
    fun `cached skill candidate cannot expose a subsequently disabled skill`() = runBlocking {
        val skill = AgentSkillEntity(
            id = "fixture", name = "review-notes", description = "Summarise notes",
            systemPrompt = "  FIRST_BODY  ", triggerCommand = null, iconName = "",
            isEnabled = true, isBuiltin = false, isImmutable = false, category = "notes", resourcePath = null,
        )
        val rows = MutableStateFlow(listOf(skill))
        val dao = object : AgentSkillDao {
            override fun observeAll() = rows
            override suspend fun insertAll(skills: List<AgentSkillEntity>): Unit = error("read only")
            override suspend fun upsert(skill: AgentSkillEntity): Unit = error("read only")
            override suspend fun setEnabled(id: String, enabled: Boolean): Unit = error("read only")
            override suspend fun deleteCustom(id: String): Unit = error("read only")
        }
        val registry = SkillRegistry()
        registry.registerProvider { SkillFilesystemProvider(AgentSkillRepository(dao)) }
        suspend fun load() = modelSkillToolResult(requireNotNull(registry.get(skill.name)))

        assertEquals(true to "【技能已加载：review-notes】（来源：filesystem）\nFIRST_BODY", load())
        rows.value = listOf(skill.copy(isEnabled = false, systemPrompt = "PRIVATE_BODY"))
        val denied = load()
        assertFalse(denied.first)
        assertFalse(denied.second.contains("BODY"))
        assertFalse(denied.second.contains(skill.name))
        rows.value = listOf(skill.copy(systemPrompt = "UPDATED_BODY"))
        assertEquals(true to "【技能已加载：review-notes】（来源：filesystem）\nUPDATED_BODY", load())
    }

    @Test
    fun `load_skill exposes name lookup parameter`() {
        val tool = ProviderClient.TOOLS.single { it.function.name == "load_skill" }
        val encoded = tool.function.parameters.toString()
        assertTrue(encoded.contains("\"name\""))
        assertTrue(tool.function.description.contains("按需加载"))
    }

    @Test
    fun `load_skill exposes optional skill relative resource path`() {
        val tool = ProviderClient.TOOLS.single { it.function.name == "load_skill" }
        val properties = tool.function.parameters["properties"]!!.jsonObject
        assertTrue(properties.containsKey("name"))
        assertTrue(properties.containsKey("path"))
        val required = tool.function.parameters["required"]!!.jsonArray.map { it.jsonPrimitive.content }
        assertEquals(listOf("name"), required)
        assertTrue(tool.function.description.contains("SKILL.md"))
    }
}

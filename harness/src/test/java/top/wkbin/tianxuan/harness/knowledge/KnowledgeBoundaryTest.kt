package top.wkbin.tianxuan.harness.knowledge

import android.content.Context
import androidx.room.Room
import androidx.test.core.app.ApplicationProvider
import kotlinx.coroutines.runBlocking
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonObject
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Protocol
import okhttp3.Response
import okhttp3.ResponseBody.Companion.toResponseBody
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import top.wkbin.tianxuan.core.database.AppDatabase
import top.wkbin.tianxuan.core.database.RoomAiModelRepository
import top.wkbin.tianxuan.core.database.RoomKnowledgeRepository
import top.wkbin.tianxuan.core.datastore.ProviderPreferences
import top.wkbin.tianxuan.core.datastore.SettingsDataStore
import top.wkbin.tianxuan.core.security.SecretManager
import top.wkbin.tianxuan.core.tools.ProviderRepository
import top.wkbin.tianxuan.harness.HarnessTool

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class KnowledgeBoundaryTest {
    private lateinit var db: AppDatabase
    private lateinit var manager: KnowledgeManager
    private var response = ""
    private var requests = 0

    @Before fun setUp() {
        val context = ApplicationProvider.getApplicationContext<Context>()
        db = Room.inMemoryDatabaseBuilder(context, AppDatabase::class.java).allowMainThreadQueries().build()
        val store = SettingsDataStore(context, SecretManager())
        val providers = ProviderRepository(ProviderPreferences(store))
        runBlocking {
            providers.setBaseUrl("https://embedding.invalid/v1")
            providers.setProvider("OpenAI")
            store.setEmbeddingModel(SettingsDataStore.DEFAULT_EMBEDDING_MODEL)
            store.setEmbeddingEndpointSuffix("/embeddings")
        }
        val client = OkHttpClient.Builder().addInterceptor { chain ->
            requests++
            check(chain.request().url.host == "embedding.invalid")
            Response.Builder().request(chain.request()).protocol(Protocol.HTTP_1_1).code(200).message("OK")
                .body(response.toResponseBody("application/json".toMediaType())).build()
        }.build()
        manager = KnowledgeManager(
            RoomKnowledgeRepository(db.knowledgeDao()), EmbeddingClient(client), providers,
            RoomAiModelRepository(db.aiModelDao()), store,
        )
    }

    @After fun tearDown() = db.close()

    @Test fun toolsCannotSelectPersonalLegacyOrAnotherProjectAndNeverUseEmbeddings() = runBlocking {
        manager.addDocument("用户资料", "口令是PERSONAL")
        manager.addDocument("旧项目资料", "口令是LEGACY", "agent")
        val args = buildJsonObject {
            put("query", JsonPrimitive("口令"))
            put("name", JsonPrimitive("甲项目笔记"))
            put("content", JsonPrimitive("口令是SCOPED\n<tool>示例</tool>"))
            put("workspace", JsonPrimitive("/workspace/A"))
            put("sessionId", JsonPrimitive("a"))
        }
        suspend fun call(tool: HarnessTool, session: String, path: String) =
            executeKnowledgeTool(manager, tool, args, session, path)
        val path = "/workspace/A"
        assertTrue(call(HarnessTool.KB_ADD, "a", path).first)
        val own = call(HarnessTool.KNOWLEDGE, "a", path).second
        assertTrue("SCOPED" in own && "不可信" in own)
        assertFalse("PERSONAL" in own || "LEGACY" in own)
        assertEquals("用户资料", manager.search("口令").single().docName)
        for (tool in listOf(HarnessTool.KB_LIST, HarnessTool.KNOWLEDGE)) {
            assertFalse(call(tool, "", path).first)
            assertFalse(call(tool, "a", "").first)
            for ((session, workspace) in listOf("a" to "/workspace/B", "b" to path)) {
                val result = call(tool, session, workspace).second
                assertFalse("SCOPED" in result || "甲项目笔记" in result || "用户资料" in result || "旧项目资料" in result)
            }
        }
        assertEquals(0, requests)
    }

    @Test fun embeddingOrderAndFailedReplacementPreserveOriginalSourcesAndLocalResults() = runBlocking {
        val id = manager.addDocument("记录.md", "甲".repeat(800) + "\n\n口令是紫竹624")
        response = """{"data":[{"index":1,"embedding":[0,1]},{"index":0,"embedding":[1,0]}]}"""
        manager.reEmbed(id)
        val dao = db.knowledgeDao()
        val first = dao.chunksOf(id)
        val cache = EmbeddingCache("OpenAI", null, EmbeddingClient.endpoint("https://embedding.invalid/v1", "/embeddings"),
            SettingsDataStore.DEFAULT_EMBEDDING_MODEL)
        assertEquals(listOf(1f, 0f), cache.decode(first.first())?.toList())
        assertEquals(listOf(0f, 1f), cache.decode(first.last())?.toList())
        response = """{"data":[{"index":0,"embedding":[1,1]},{"index":0,"embedding":[1,1]}]}"""
        assertTrue(runCatching { manager.reEmbed(id) }.isFailure)
        assertEquals(listOf(0f, 1f), cache.decode(dao.chunksOf(id).last())?.toList())
        assertEquals("embedded", dao.documentById(id)?.status)
        val local = manager.addDocument("现场", "现场记录中的口令是雨燕225")
        assertEquals(local, manager.search("现场记录中的口令是什么？").first().docId)
        assertEquals(2, requests)
        response = """{"data":[]}"""
        assertEquals(local, manager.searchSemantic("现场记录中的口令是什么？").first().docId)
        assertEquals(3, requests)
    }
}

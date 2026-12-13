package top.wkbin.tianxuan.harness.knowledge

import android.content.Context
import androidx.room.Room
import androidx.test.core.app.ApplicationProvider
import kotlinx.coroutines.runBlocking
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Protocol
import okhttp3.Response
import okhttp3.ResponseBody.Companion.toResponseBody
import okio.Buffer
import org.junit.After
import org.junit.Assert.*
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import top.wkbin.tianxuan.core.database.AiModelEntity
import top.wkbin.tianxuan.core.database.AppDatabase
import top.wkbin.tianxuan.core.database.RoomAiModelRepository
import top.wkbin.tianxuan.core.database.RoomKnowledgeRepository
import top.wkbin.tianxuan.core.database.toEmbeddingBytes
import top.wkbin.tianxuan.core.datastore.ProviderPreferences
import top.wkbin.tianxuan.core.datastore.SettingsDataStore
import top.wkbin.tianxuan.core.security.SecretManager
import top.wkbin.tianxuan.core.tools.ProviderRepository

/** The two fake models use the same dimensions and opposite axes. No request reaches a real endpoint. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class EmbeddingIdentityTest {
    private lateinit var db: AppDatabase
    private lateinit var prefs: SettingsDataStore
    private lateinit var provider: ProviderRepository
    private lateinit var manager: KnowledgeManager
    private val calls = mutableListOf<String>()
    private var widerQuery = false
    private var beforeReturn: (() -> Unit)? = null
    private val dawn = "晨钟声与灯塔前日出"
    private val winter = "松鼠抱着橡果过冬"
    private val query = "黎明" // semantically related to dawn, no shared characters
    private val base = "https://fixture.invalid/v1"
    private val dao get() = db.knowledgeDao()

    @Before fun setup() = runBlocking {
        val context = ApplicationProvider.getApplicationContext<Context>()
        db = Room.inMemoryDatabaseBuilder(context, AppDatabase::class.java).allowMainThreadQueries().build()
        prefs = SettingsDataStore(context, SecretManager())
        provider = ProviderRepository(ProviderPreferences(prefs))
        provider.setBaseUrl(base)
        provider.setProvider("mock-provider")
        prefs.setEmbeddingModel("mock-A")
        prefs.setEmbeddingEndpointSuffix("/embeddings")
        val fake = OkHttpClient.Builder().addInterceptor { chain ->
            val request = chain.request()
            check(request.url.host.endsWith(".invalid") && request.header("Authorization") == null)
            val body = Json.parseToJsonElement(Buffer().apply { request.body!!.writeTo(this) }.readUtf8()).jsonObject
            val model = body.getValue("model").jsonPrimitive.content
            val input = body.getValue("input").jsonArray.single().jsonPrimitive.content
            calls += model
            val positive = input == dawn || input == query || input == "日出"
            val vector = if (widerQuery) "[1,0,0]" else when (model) {
                "mock-A" -> if (positive) "[1,0]" else "[0,1]"
                "mock-B" -> if (positive) "[0,1]" else "[1,0]"
                else -> error("unrecognized synthetic model")
            }
            beforeReturn?.also { beforeReturn = null }?.invoke()
            val result = """{"data":[{"index":0,"embedding":$vector}]}"""
            Response.Builder().request(request).protocol(Protocol.HTTP_1_1).code(200).message("OK")
                .body(result.toResponseBody("application/json".toMediaType())).build()
        }.build()
        manager = KnowledgeManager(RoomKnowledgeRepository(dao), EmbeddingClient(fake), provider,
            RoomAiModelRepository(db.aiModelDao()), prefs)
    }

    @After fun close() = db.close()

    private suspend fun indexed(name: String, text: String): String =
        manager.addDocument(name, text).also { manager.reEmbed(it) }

    private suspend fun assertLexicalOnly(id: String) {
        val count = calls.size
        assertEquals(emptyList<String>(), manager.searchSemantic(query).map { it.docName })
        assertEquals(id, manager.searchSemantic("日出").single().docId)
        assertEquals(id, manager.search("@kb:#$id 日出").single().docId)
        assertEquals("no compatible cache: no query transmission", count, calls.size)
    }

    @Test fun sameWidthModelSwitchMustNotInvertRankingOrSendWithoutEligibleVectors() = runBlocking {
        val a = indexed("A", dawn)
        val b = indexed("B", winter)
        assertEquals(a, manager.searchSemantic(query).single().docId)
        prefs.setEmbeddingModel("mock-B")
        assertLexicalOnly(a)
        manager.reEmbed(a)
        // Mixed cache: the second document is still in A-space, so only the reindexed first may match.
        assertEquals(listOf(a), manager.searchSemantic(query).map { it.docId })
        val n = calls.size
        assertTrue(manager.searchSemantic("@kb:#$b $query").isEmpty())
        assertEquals(n, calls.size)
        manager.reEmbed(b)
        assertEquals(a, manager.searchSemantic(query).single().docId)
        assertEquals(listOf("mock-A", "mock-A", "mock-A", "mock-B", "mock-B", "mock-B", "mock-B"), calls)
    }

    @Test fun globalProviderProfileAndEndpointArePartOfTheSpace() = runBlocking {
        val a = indexed("A", dawn)
        provider.setBaseUrl("https://another.invalid/v1")
        assertLexicalOnly(a)
        provider.setBaseUrl("https://FIXTURE.invalid:443/v1/")
        prefs.setEmbeddingEndpointSuffix("embeddings")
        assertEquals(a, manager.searchSemantic(query).single().docId)
        prefs.setEmbeddingEndpointSuffix("/v2/vector")
        assertLexicalOnly(a)
        prefs.setEmbeddingEndpointSuffix("/embeddings")
        provider.setProvider("other-provider")
        assertLexicalOnly(a)
        provider.setProvider("mock-provider")
        val profile = AiModelEntity("p1", "local", "mock-provider", "chat", base, isActive = true, createdAt = 1)
        db.aiModelDao().upsert(profile)
        assertLexicalOnly(a)
        manager.reEmbed(a)
        db.aiModelDao().upsert(profile.copy(name = "renamed"))
        assertEquals(a, manager.searchSemantic(query).single().docId)
        db.aiModelDao().upsert(profile.copy(id = "p2", isActive = false))
        db.aiModelDao().activate("p2")
        assertLexicalOnly(a)
    }

    @Test fun legacyAndDamagedCachesNeverReplaceOrHideTheOriginalText() = runBlocking {
        val a = indexed("A", dawn)
        val chunk = dao.chunksOf(a).single()
        val bytes = requireNotNull(chunk.embedding)
        for (damaged in listOf(
            floatArrayOf(1f, 0f).toEmbeddingBytes(), byteArrayOf(1, 2, 3), bytes.copyOf(bytes.size - 1),
            bytes.copyOf().also { it[it.lastIndex] = (it.last().toInt() xor 1).toByte() },
        )) {
            dao.upsertChunks(listOf(chunk.copy(embedding = damaged)))
            assertLexicalOnly(a)
            assertEquals(dawn, dao.chunksOf(a).single().text)
        }
        dao.upsertChunks(listOf(chunk.copy(text = "另一份日出记录")))
        assertLexicalOnly(a)
        manager.reEmbed(a)
        assertEquals("另一份日出记录", dao.chunksOf(a).single().text)
    }

    @Test fun unavailableOrUnsafeTargetAndChangedDimensionsKeepLexicalSearch() = runBlocking {
        val a = indexed("A", dawn)
        val bytes = dao.chunksOf(a).single().embedding
        for (invalid in listOf("https://user@fixture.invalid/v1", "https://fixture.invalid/v1?version=2",
            "https://fixture.invalid/v1#part", "not-a-service")) {
            provider.setBaseUrl(invalid)
            assertLexicalOnly(a)
            assertTrue(runCatching { manager.reEmbed(a) }.isFailure)
        }
        assertEquals(1, calls.size)
        provider.setBaseUrl(base)
        widerQuery = true
        assertTrue(manager.searchSemantic(query).isEmpty())
        assertEquals(a, manager.searchSemantic("日出").single().docId)
        assertArrayEquals(bytes, dao.chunksOf(a).single().embedding)
    }

    @Test fun concurrentSwitchDiscardsInFlightSemanticScoreAndPreservesExistingCache() = runBlocking {
        val a = indexed("A", dawn)
        val saved = dao.chunksOf(a).single().embedding
        beforeReturn = { runBlocking { prefs.setEmbeddingModel("mock-B") } }
        assertTrue(manager.searchSemantic(query).isEmpty())
        beforeReturn = { runBlocking { prefs.setEmbeddingModel("mock-A") } }
        assertTrue(runCatching { manager.reEmbed(a) }.isFailure)
        assertArrayEquals(saved, dao.chunksOf(a).single().embedding)
        assertEquals(a, manager.searchSemantic(query).single().docId)
    }
}

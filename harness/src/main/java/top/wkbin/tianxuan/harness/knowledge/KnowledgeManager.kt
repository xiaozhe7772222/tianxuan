package top.wkbin.tianxuan.harness.knowledge

import java.security.MessageDigest
import java.util.UUID
import kotlin.math.sqrt
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import top.wkbin.tianxuan.core.database.AiModelRepository
import top.wkbin.tianxuan.core.database.KbChunkEntity
import top.wkbin.tianxuan.core.database.KbDocumentEntity
import top.wkbin.tianxuan.core.database.KnowledgeRepository
import top.wkbin.tianxuan.core.datastore.SettingsDataStore
import top.wkbin.tianxuan.core.tools.ProviderRepository

/** Local-first. Only an explicit embedding or semantic-search action contacts the embedding service. */
class KnowledgeManager(
    private val repository: KnowledgeRepository,
    private val embeddingClient: EmbeddingClient,
    private val providerRepository: ProviderRepository,
    private val aiModelRepository: AiModelRepository,
    private val settingsDataStore: SettingsDataStore,
) {
    val documents get() = repository.observeDocuments().map { docs ->
        docs.map { doc ->
            // Before 0.43 a failed embed reported zero chunks despite retaining usable text in Room.
            if (doc.status !in setOf("error", "embedding", "partial")) return@map doc
            val count = repository.chunksOf(doc.id).size
            if (count == 0) doc.copy(status = "error", errorMessage = "没有可用片段，请重新导入")
            else doc.copy(status = "local", chunkCount = count, errorMessage = null)
        }
    }

    /** No remote call and no intermediate "embedding" state on local import. */
    suspend fun addDocument(name: String, content: String, source: String = "text"): String =
        withContext(Dispatchers.Default) {
            require(name.isNotBlank() && name.trim().length <= 200) { "文档名称须为 1 至 200 字" }
            require(content.isNotBlank()) { "文档内容为空" }
            require(content.length <= MAX_BYTES && content.toByteArray().size <= MAX_BYTES) { "文档不能超过 1 MiB" }
            val id = UUID.randomUUID().toString()
            val chunks = TextChunker.chunk(content).filter { it.isNotBlank() }.mapIndexed { index, text ->
                KbChunkEntity("${id}_$index", id, index, text, tokenCount = text.length / 4)
            }
            require(chunks.isNotEmpty()) { "文档内容为空" }
            val doc = KbDocumentEntity(
                id = id, name = name.trim(), source = source, contentHash = sha256(content),
                status = "local", chunkCount = chunks.size,
            )
            repository.insertIndexedDocument(doc, chunks)
            id
        }

    suspend fun removeDocument(docId: String) = repository.deleteDocument(docId)

    /** Keep the original chunks and vectors intact on cancellation, partial response or provider error. */
    suspend fun reEmbed(docId: String) {
        val doc = repository.documentById(docId) ?: return
        require(doc.isPersonalDocument()) { "只能为个人文档生成向量" }
        val chunks = repository.chunksOf(docId)
        require(chunks.isNotEmpty()) { "没有可用片段，请重新导入" }
        val cfg = providerConfig()
        val key = cfg.readKey()
        val updated = withContext(Dispatchers.Default) {
            chunks.chunked(16).flatMap { batch ->
                check(cfg.cache.sameSpace(providerConfig().cache)) { "嵌入配置已改变，请重新生成" }
                val vectors = embeddingClient.embed(batch.map { it.text }, cfg.baseUrl, key, cfg.model, cfg.endpointSuffix)
                check(vectors.size == batch.size) { "嵌入结果不完整，本地索引未改变" }
                batch.zip(vectors) { chunk, vector -> chunk.copy(embedding = cfg.cache.encode(chunk, vector)) }
            }
        }
        check(updated.map { it.embedding?.size }.distinct().size == 1) { "向量维度不一致" }
        check(cfg.cache.sameSpace(providerConfig().cache)) { "嵌入配置已改变，本地索引未改变" }
        repository.upsertChunks(updated)
        repository.updateDocumentStatus(docId, "embedded", chunks.size, null, System.currentTimeMillis())
    }

    suspend fun search(query: String, topK: Int = 5): List<KnowledgeHit> =
        searchPersonal(query, topK, semantic = false)

    suspend fun searchSemantic(query: String, topK: Int = 5): List<KnowledgeHit> =
        searchPersonal(query, topK, semantic = true)

    private suspend fun searchPersonal(query: String, topK: Int, semantic: Boolean): List<KnowledgeHit> {
        if (query.isBlank() || topK <= 0) return emptyList()
        val docs = repository.allDocuments().filter { it.isPersonalDocument() }
        if (KnowledgeReference.requested(query)) {
            val ref = KnowledgeReference.parse(query) ?: return emptyList()
            val doc = ref.resolve(docs) ?: return emptyList()
            return rank(listOf(doc), ref.question, topK, semantic)
        }
        return rank(docs, query, topK, semantic)
    }

    /** Scope comes from the host, never the model's tool arguments. */
    internal suspend fun scopedDocuments(scope: String): List<KbDocumentEntity> =
        repository.allDocuments().filter { scope.startsWith("agent:v1:") && it.source == scope }

    internal suspend fun scopedSearch(scope: String, query: String, topK: Int): List<KnowledgeHit> =
        rank(scopedDocuments(scope), query, topK, semantic = false)

    /** Bounded top-k across documents. A vector on one row never excludes local or legacy text rows. */
    private suspend fun rank(
        docs: List<KbDocumentEntity>, query: String, topK: Int, semantic: Boolean,
    ): List<KnowledgeHit> = withContext(Dispatchers.Default) {
        if (query.isBlank() || docs.isEmpty()) return@withContext emptyList()
        val input = query.take(4_000)
        val lexical = KnowledgeQuery(input)
        val cfg = if (semantic) availableConfig() else null
        var attempted = false
        var vector: FloatArray? = null
        val limit = topK.coerceIn(1, 10)
        val best = ArrayList<KnowledgeHit>(limit + 1)
        for (doc in docs) {
            for (chunk in repository.chunksOf(doc.id)) {
                currentCoroutineContext().ensureActive()
                if (chunk.docId != doc.id || chunk.text.isBlank()) continue
                val local = lexical.score(chunk.text)
                // Do not transmit even the query until this exact selection has a compatible cache.
                val cached = cfg?.cache?.decode(chunk)
                if (cached != null && !attempted) {
                    attempted = true
                    vector = queryVector(input, cfg)
                }
                val similarity = if (vector != null && cached != null) cosineSimilarity(vector, cached) else 0f
                val score = if (similarity > 0.45f) maxOf(local, similarity * 0.8f) else local
                if (score <= 0 || (best.size == limit && score <= best.last().score)) continue
                best += KnowledgeHit(doc.id, doc.name, chunk.text, score, chunk.chunkIndex, doc.source)
                best.sortByDescending { it.score }
                if (best.size > limit) best.removeAt(limit)
            }
        }
        // A preference switch while the provider was responding invalidates the entire semantic ranking.
        if (vector != null && cfg != null && !cfg.cache.sameSpace(availableConfig()?.cache)) {
            rank(docs, input, topK, semantic = false)
        } else best
    }

    private suspend fun queryVector(query: String, cfg: EmbeddingConfig): FloatArray? = try {
        withTimeoutOrNull(6_000L) {
            val key = cfg.readKey()
            if (!cfg.cache.sameSpace(providerConfig().cache)) return@withTimeoutOrNull null
            embeddingClient.embed(listOf(query), cfg.baseUrl, key, cfg.model, cfg.endpointSuffix).singleOrNull()
        }
    } catch (cancel: CancellationException) {
        throw cancel
    } catch (_: Exception) {
        null
    }

    private suspend fun availableConfig(): EmbeddingConfig? = try {
        providerConfig()
    } catch (cancel: CancellationException) {
        throw cancel
    } catch (_: Exception) {
        null
    }

    /** Cache identity contains only non-secret settings. A cache miss never needs to fetch the key. */
    private suspend fun providerConfig(): EmbeddingConfig {
        val active = aiModelRepository.activeModel()
        val baseUrl = (active?.baseUrl ?: providerRepository.baseUrl.first()).trim()
        require(baseUrl.isNotBlank()) { "未配置嵌入服务" }
        val model = settingsDataStore.embeddingModel.first()
        val suffix = settingsDataStore.embeddingEndpointSuffix.first()
        val cache = EmbeddingCache(
            active?.provider ?: providerRepository.provider.first(), active?.id,
            EmbeddingClient.endpoint(baseUrl, suffix), model,
        )
        return EmbeddingConfig(baseUrl, model, suffix, cache) {
            if (active == null) providerRepository.readApiKey()
            else active.secretRef.takeIf { it.isNotBlank() }?.let { providerRepository.readModelApiKeys(it).firstOrNull() }
        }
    }

    private class EmbeddingConfig(
        val baseUrl: String,
        val model: String,
        val endpointSuffix: String,
        val cache: EmbeddingCache,
        val readKey: suspend () -> String?,
    )

    companion object {
        const val MAX_BYTES = 1024 * 1024

        /** Session + exact bound workspace. Unknown scopes never inherit old unscoped records. */
        internal fun agentScope(sessionId: String, workspace: String): String? {
            if (sessionId.isBlank() || workspace.isBlank() || '\u0000' in sessionId || '\u0000' in workspace) return null
            return "agent:v1:" + sha256("$sessionId\u0000$workspace")
        }

        fun cosineSimilarity(a: FloatArray, b: FloatArray): Float {
            if (a.size != b.size || a.isEmpty()) return 0f
            var dot = 0.0
            var normA = 0.0
            var normB = 0.0
            for (i in a.indices) {
                dot += a[i].toDouble() * b[i]
                normA += a[i].toDouble() * a[i]
                normB += b[i].toDouble() * b[i]
            }
            val denom = sqrt(normA) * sqrt(normB)
            return if (denom == 0.0 || !denom.isFinite()) 0f else (dot / denom).toFloat()
        }

        private fun sha256(text: String): String =
            MessageDigest.getInstance("SHA-256").digest(text.toByteArray()).joinToString("") { "%02x".format(it) }
    }
}

package top.wkbin.tianxuan.harness.knowledge

import java.nio.ByteBuffer
import java.nio.ByteOrder
import org.junit.Assert.*
import org.junit.Test
import top.wkbin.tianxuan.core.database.KbChunkEntity
import top.wkbin.tianxuan.core.database.toEmbedding
import top.wkbin.tianxuan.core.database.toEmbeddingBytes

class EmbeddingCacheTest {
    private val provider = "fixture-provider"
    private val profile = "fixture-profile"
    private val model = "fixture-model"
    private val endpoint = EmbeddingClient.endpoint("https://unit.invalid/v1", "/embeddings")
    private val cache = EmbeddingCache(provider, profile, endpoint, model)
    private val chunk = KbChunkEntity("c", "d", 1, "晨钟与日出。")
    private val vector = floatArrayOf(1f, 0f)
    private val bytes = cache.encode(chunk, vector)

    @Test fun framedDataBindsDocumentChunkAndPayloadWithoutStoringLabels() {
        val saved = chunk.copy(embedding = bytes)
        assertArrayEquals(vector, cache.decode(saved), 0f)
        assertNull(cache.decode(saved.copy(docId = "e")))
        assertNull(cache.decode(saved.copy(id = "other")))
        assertNull(cache.decode(saved.copy(chunkIndex = 2)))
        assertNull(cache.decode(saved.copy(text = "日出与晨钟。")))
        val printable = bytes.toString(Charsets.ISO_8859_1)
        for (s in listOf(provider, profile, endpoint.host, endpoint.encodedPath, model)) {
            assertFalse(printable.contains(s))
        }
        assertFalse(cache.sameSpace(EmbeddingCache(provider, null, endpoint, model)))
        assertFalse(cache.sameSpace(EmbeddingCache(provider, profile, endpoint, model.uppercase())))
        val a = EmbeddingCache("x:y", "z", endpoint, model)
        val b = EmbeddingCache("x", "y:z", endpoint, model)
        assertFalse(a.sameSpace(b))
    }

    @Test fun unknownVersionTruncationLegacyAndLargeDimensionAreOnlyCacheMisses() {
        fun altered(offset: Int, value: Int) = bytes.copyOf().also {
            ByteBuffer.wrap(it).order(ByteOrder.LITTLE_ENDIAN).putInt(offset, value)
        }
        val legacy = FloatArray(16) { 1f }.toEmbeddingBytes()
        for (bad in listOf(
            legacy, altered(0, 0), altered(4, 2), altered(8, Int.MAX_VALUE),
            altered(8, -1), bytes.copyOf(44), bytes.copyOf(bytes.size - 1), bytes + ByteArray(4),
        )) assertNull(cache.decode(chunk.copy(embedding = bad)))
        // A 0.43 reader sees non-finite leading float, even if dimensions accidentally line up.
        val oldReader = bytes.toEmbedding()
        assertTrue(oldReader.first().isNaN())
        assertEquals(0f, KnowledgeManager.cosineSimilarity(oldReader, FloatArray(oldReader.size) { 1f }), 0f)
        for (invalid in listOf(floatArrayOf(), floatArrayOf(0f), floatArrayOf(Float.NaN), floatArrayOf(Float.POSITIVE_INFINITY))) {
            assertThrows(IllegalArgumentException::class.java) { cache.encode(chunk, invalid) }
        }
    }

    @Test fun endpointNormalizationDoesNotAcceptUserInfoQueryOrFragment() {
        val equivalent = EmbeddingClient.endpoint("https://UNIT.invalid:443/v1/", "embeddings")
        assertTrue(cache.sameSpace(EmbeddingCache(provider, profile, equivalent, model)))
        for (url in listOf("https://user@unit.invalid/v1", "https://unit.invalid/v1?version=2", "https://unit.invalid/v1#part")) {
            assertThrows(IllegalArgumentException::class.java) {
                EmbeddingCache(provider, profile, EmbeddingClient.endpoint(url, "/embeddings"), model)
            }
        }
        for (suffix in listOf("/embeddings?version=2", "/embeddings#part")) {
            assertThrows(IllegalArgumentException::class.java) {
                EmbeddingCache(provider, profile, EmbeddingClient.endpoint("https://unit.invalid/v1", suffix), model)
            }
        }
    }
}

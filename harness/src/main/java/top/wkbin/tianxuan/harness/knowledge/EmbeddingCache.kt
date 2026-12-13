package top.wkbin.tianxuan.harness.knowledge

import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.security.MessageDigest
import okhttp3.HttpUrl
import top.wkbin.tianxuan.core.database.KbChunkEntity
import top.wkbin.tianxuan.core.database.toEmbedding
import top.wkbin.tianxuan.core.database.toEmbeddingBytes

/**
 * Versioned envelope in the existing optional BLOB. Unknown, raw 0.43 and damaged vectors are
 * cache misses, never a reason to drop document text. No secret, URL or model string is stored.
 * The binding detects stale/misplaced bytes; it is a checksum, not an authenticity guarantee.
 */
internal class EmbeddingCache(
    provider: String,
    profileId: String?,
    endpoint: HttpUrl,
    model: String,
) {
    init {
        require(model.isNotBlank() && endpoint.username.isEmpty() && endpoint.password.isEmpty() &&
            endpoint.query == null && endpoint.fragment == null) { "请使用不含凭据、查询参数和片段的嵌入端点" }
    }

    private val identity = sha256(
        "knowledge-vector-v1", if (profileId == null) "global" else "profile",
        profileId.orEmpty(), provider, endpoint.toString(), model,
    ).digest()

    fun sameSpace(other: EmbeddingCache?) = other != null && identity.contentEquals(other.identity)

    private fun binding(chunk: KbChunkEntity, body: ByteArray): ByteArray {
        val digest = sha256(chunk.docId, chunk.id, chunk.chunkIndex.toString(), chunk.text)
        digest.update(identity)
        return digest.digest(body)
    }

    fun encode(chunk: KbChunkEntity, vector: FloatArray): ByteArray {
        require(vector.all { it.isFinite() } && vector.any { it != 0f }) { "嵌入向量不可用" }
        val payload = vector.toEmbeddingBytes()
        return ByteBuffer.allocate(HEADER + payload.size).order(ByteOrder.LITTLE_ENDIAN)
            .putInt(MAGIC).putInt(VERSION).putInt(vector.size)
            .put(binding(chunk, payload)).put(payload).array()
    }

    fun decode(chunk: KbChunkEntity): FloatArray? {
        val raw = chunk.embedding ?: return null
        if (raw.size <= HEADER || (raw.size - HEADER) % 4 != 0) return null
        val stream = ByteBuffer.wrap(raw).order(ByteOrder.LITTLE_ENDIAN)
        if (stream.int != MAGIC || stream.int != VERSION || stream.int != (raw.size - HEADER) / 4) return null
        val expected = ByteArray(32)
        stream.get(expected)
        val payload = raw.copyOfRange(HEADER, raw.size)
        if (!MessageDigest.isEqual(expected, binding(chunk, payload))) return null
        return payload.toEmbedding().takeIf { values -> values.all { it.isFinite() } && values.any { it != 0f } }
    }

    private companion object {
        // A quiet NaN in the old raw-float format: old cosine scoring also rejects a downgraded cache.
        const val MAGIC = 0x7fc05458
        const val VERSION = 1
        const val HEADER = 4 + 4 + 4 + 32

        fun sha256(vararg fields: String): MessageDigest {
            val digest = MessageDigest.getInstance("SHA-256")
            for (field in fields) {
                val bytes = field.toByteArray(Charsets.UTF_8)
                digest.update(ByteBuffer.allocate(4).putInt(bytes.size).array())
                digest.update(bytes)
            }
            return digest
        }
    }
}

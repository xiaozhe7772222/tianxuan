package top.wkbin.tianxuan.core.database

import androidx.room.Entity
import androidx.room.ForeignKey
import androidx.room.Index
import androidx.room.PrimaryKey

/**
 * RAG 知识库文档。正文和可选向量缓存分离；状态仅记录上次操作，不证明匹配当前模型。
 */
@Entity(tableName = "kb_documents")
data class KbDocumentEntity(
    @PrimaryKey val id: String,
    /** 知识库文档名，用于手动 @kb:名称 引用。 */
    val name: String,
    /** 来源说明：text / workspace / import */
    val source: String = "text",
    /** 内容 SHA-256，用于去重与变更检测。 */
    val contentHash: String = "",
    /** local / embedded；旧版也有 pending / embedding / error */
    val status: String = "pending",
    val chunkCount: Int = 0,
    val errorMessage: String? = null,
    val createdAt: Long = System.currentTimeMillis(),
    val updatedAt: Long = System.currentTimeMillis(),
)

/**
 * 分块文本始终可本地检索。0.44 起 embedding 使用带来源校验的版本封装，不改 Room 表结构。
 */
@Entity(
    tableName = "kb_chunks",
    foreignKeys = [
        ForeignKey(
            entity = KbDocumentEntity::class,
            parentColumns = ["id"],
            childColumns = ["docId"],
            onDelete = ForeignKey.CASCADE,
        ),
    ],
    indices = [Index("docId")],
)
data class KbChunkEntity(
    @PrimaryKey val id: String,
    val docId: String,
    val chunkIndex: Int,
    val text: String,
    /** 可选缓存，旧版裸向量无模型归属，不用于语义排序。 */
    val embedding: ByteArray? = null,
    val tokenCount: Int = 0,
)

/** 裸向量 → LE float32 载荷。新缓存需先封装再落库。 */
fun FloatArray.toEmbeddingBytes(): ByteArray {
    val bytes = ByteArray(size * 4)
    var i = 0
    for (value in this) {
        val bits = java.lang.Float.floatToIntBits(value)
        bytes[i] = (bits and 0xFF).toByte()
        bytes[i + 1] = ((bits shr 8) and 0xFF).toByte()
        bytes[i + 2] = ((bits shr 16) and 0xFF).toByte()
        bytes[i + 3] = ((bits shr 24) and 0xFF).toByte()
        i += 4
    }
    return bytes
}

/** 只解码已校验并取出的裸 LE float32 载荷；不解析缓存头。 */
fun ByteArray.toEmbedding(): FloatArray {
    val floats = FloatArray(size / 4)
    var i = 0
    for (j in floats.indices) {
        val b0 = this[i].toInt() and 0xFF
        val b1 = this[i + 1].toInt() and 0xFF
        val b2 = this[i + 2].toInt() and 0xFF
        val b3 = this[i + 3].toInt() and 0xFF
        floats[j] = java.lang.Float.intBitsToFloat(b0 or (b1 shl 8) or (b2 shl 16) or (b3 shl 24))
        i += 4
    }
    return floats
}
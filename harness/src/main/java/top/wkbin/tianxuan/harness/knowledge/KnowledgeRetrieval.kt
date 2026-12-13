package top.wkbin.tianxuan.harness.knowledge

import java.text.Normalizer
import top.wkbin.tianxuan.core.database.KbDocumentEntity

/** Only a dedicated leading reference selects one personal document. Never parse tool or document text. */
data class KnowledgeReference(val selector: String, val question: String) {
    fun resolve(documents: List<KbDocumentEntity>): KbDocumentEntity? {
        if (selector.isBlank()) return null
        return documents.singleOrNull { doc ->
            doc.isPersonalDocument() &&
                if (selector.startsWith("#")) doc.id == selector.drop(1) else doc.name == selector
        }
    }

    companion object {
        private val pattern = Regex("""^@kb:(?:"([^"\r\n]+)"|([^\s"]+))(?:\s+|$)""")
        fun requested(text: String): Boolean = text.trimStart().startsWith("@kb:")
        fun parse(text: String): KnowledgeReference? {
            val input = text.trimStart()
            val match = pattern.find(input) ?: return null
            val selector = match.groupValues[1].ifEmpty { match.groupValues[2] }
            val question = input.substring(match.range.last + 1).trim()
            if (selector.isBlank() || question.contains("@kb:")) return null
            return KnowledgeReference(selector, question)
        }

        fun validatedQuestion(text: String): KnowledgeReference {
            val ref = parse(text)
            require(ref != null && ref.question.isNotBlank()) { "请在开头用 @ 选择一份文档，再输入问题" }
            require(ref.question.length <= 4_000) { "知识库问题请缩短至 4000 字以内" }
            return ref
        }

        /** Picker links use the stored identity, not a mutable / non-unique / untrusted file name. */
        fun token(id: String): String = "@kb:#$id"
    }
}

/** Unknown-scope legacy agent/workspace records are visible for local management, never auto-assigned. */
fun KbDocumentEntity.isPersonalDocument(): Boolean = source == "text" || source == "import"

data class KnowledgeHit(
    val docId: String,
    val docName: String,
    val text: String,
    val score: Float,
    val chunkIndex: Int = 0,
    val source: String = "text",
)

/** Small local index: Chinese bigrams and whole alphanumeric terms, not an entire question as one token. */
internal class KnowledgeQuery(input: String) {
    private val query = normalize(input).trim { it.isWhitespace() || it in "，。？！,.?!" }
    private val terms = words.findAll(query).flatMap { word ->
        val value = word.value
        if (value.length < 2 || value[0] !in '\u3400'..'\u9fff') sequenceOf(value)
        else (0 until value.lastIndex).asSequence().map { value.substring(it, it + 2) }
    }.filterNot { it in stopWords }.distinct().take(64).toList()

    fun score(text: String): Float {
        if (query.isBlank()) return 0f
        val candidate = normalize(text)
        if (candidate.contains(query)) return 1f
        if (terms.isEmpty()) return 0f
        val matches = terms.count { it in candidate }
        return (0.9f * matches) / terms.size
    }

    private companion object {
        fun normalize(input: String) = Normalizer.normalize(input, Normalizer.Form.NFKC).lowercase()
        val words = Regex("""[\u3400-\u9fff]+|[\p{L}\p{N}&&[^\u3400-\u9fff]]+""")
        val stopWords = setOf(
            "的", "了", "是", "有", "吗", "呢", "请", "问", "请问", "告诉", "诉我", "什么", "为什", "怎么",
            "多少", "是什", "的是", "在哪", "哪里", "如何", "有关", "是否", "可以", "能否", "文档", "中的",
            "the", "is", "it", "a", "an", "of", "in", "to", "how", "what", "when", "where", "which",
            "are", "does", "do", "be", "please", "tell", "me", "and", "for", "this", "that", "from",
        )
    }
}

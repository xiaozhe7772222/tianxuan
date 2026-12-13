package top.wkbin.tianxuan.ui.chat

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import top.wkbin.tianxuan.core.database.KbDocumentEntity
import top.wkbin.tianxuan.harness.AssistantText
import top.wkbin.tianxuan.harness.knowledge.KnowledgeReference
import top.wkbin.tianxuan.harness.knowledge.isPersonalDocument
import top.wkbin.tianxuan.ui.components.RuntimeCard
import top.wkbin.tianxuan.ui.components.RuntimeIconName
import top.wkbin.tianxuan.ui.components.RuntimeTextButton

/** Validate before consuming a draft or publishing any guest path. A KB question is never a steer. */
internal fun <A> SessionComposerDrafts<A>.takeForChat(
    owner: String,
    running: Boolean,
    notice: (String) -> Unit,
    publish: (List<A>) -> List<A>?,
): DraftContent<A>? {
    val draft = current()
    if (owner != draft.owner) return null
    val text = draft.content.text
    if (!KnowledgeReference.requested(text)) return takeForSend(owner, publish)
    val warning = when {
        draft.processing || draft.content.attachments.isNotEmpty() -> "知识库问答不发送附件，请先移除附件或单独发送。"
        running -> "请等当前任务结束后再发送知识库问题。"
        else -> try {
            KnowledgeReference.validatedQuestion(text)
            null
        } catch (invalid: IllegalArgumentException) {
            invalid.message ?: "请选择一份文档并输入问题。"
        }
    }
    if (warning != null) {
        notice(warning)
        return null
    }
    return takeForSend(owner) { it.takeIf(List<A>::isEmpty) }
}

internal fun KbDocumentEntity.knowledgeMention() = MentionItem(
    id = KnowledgeReference.token(id).removePrefix("@"),
    name = name,
    description = "${id.take(8)} · 本轮向模型发送相关片段，不使用工具",
    category = "知识库",
    type = MentionType.KNOWLEDGE,
    icon = RuntimeIconName.Document,
)

internal fun knowledgeSuggestions(docs: List<KbDocumentEntity>, query: String): List<MentionItem> {
    val term = query.removePrefix("kb:").removePrefix("知识库")
    return docs.asSequence()
        .filter { it.isPersonalDocument() && it.chunkCount > 0 }
        .filter { term.isBlank() || term == "kb" || it.name.contains(term, ignoreCase = true) }
        .map { it.knowledgeMention() }.toList()
}

/** Picker-selected names never become executable prompt text. An existing choice is replaced, not merged. */
internal fun selectKnowledgeMention(prefix: String, item: MentionItem): String {
    val question = KnowledgeReference.parse(prefix)?.question ?: prefix.trim()
    return "@${item.id} $question"
}

/** Plain, expandable original passages, independent of any claims / links fabricated in the reply. */
@Composable
internal fun KnowledgeReply(message: AssistantText) {
    SelectionContainer {
        Text(message.text, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.fillMaxWidth())
    }
    Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
        Text("本轮提供给模型的原文", style = MaterialTheme.typography.labelMedium)
        message.knowledgeSources.forEachIndexed { index, source ->
            var expanded by remember(message.id, source.docId, source.chunkIndex) { mutableStateOf(false) }
            RuntimeCard(Modifier.fillMaxWidth(), onClick = { expanded = !expanded }) {
                Text(
                    "[${index + 1}] ${source.name}", style = MaterialTheme.typography.titleSmall,
                    maxLines = 2, overflow = TextOverflow.Ellipsis,
                )
                val origin = if (source.source == "import") "导入文件" else "粘贴文本"
                Text("$origin · 片段 ${source.chunkIndex + 1} · ${source.docId.take(8)}",
                    style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
                RuntimeTextButton(onClick = { expanded = !expanded }) {
                    Text(if (expanded) "收起原文" else "查看原文")
                }
                if (expanded) SelectionContainer { Text(source.excerpt, style = MaterialTheme.typography.bodyMedium) }
            }
        }
    }
}

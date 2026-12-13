package top.wkbin.tianxuan.ui.knowledge

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.widget.Toast
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import org.koin.compose.viewmodel.koinViewModel
import top.wkbin.tianxuan.core.database.KbDocumentEntity
import top.wkbin.tianxuan.harness.knowledge.KnowledgeHit
import top.wkbin.tianxuan.harness.knowledge.KnowledgeReference
import top.wkbin.tianxuan.harness.knowledge.isPersonalDocument
import top.wkbin.tianxuan.ui.components.RuntimeAlertDialog
import top.wkbin.tianxuan.ui.components.RuntimeButton
import top.wkbin.tianxuan.ui.components.RuntimeCard
import top.wkbin.tianxuan.ui.components.RuntimeCircularProgressIndicator
import top.wkbin.tianxuan.ui.components.RuntimeIcon
import top.wkbin.tianxuan.ui.components.RuntimeIconButton
import top.wkbin.tianxuan.ui.components.RuntimeIconName
import top.wkbin.tianxuan.ui.components.RuntimeOutlinedButton
import top.wkbin.tianxuan.ui.components.RuntimeTextButton
import top.wkbin.tianxuan.ui.components.RuntimeTopBar

@Composable
fun KnowledgeScreen(
    onBack: () -> Unit,
    viewModel: KnowledgeViewModel = koinViewModel(),
) {
    val context = LocalContext.current
    val documents by viewModel.documents.collectAsStateWithLifecycle()
    val query by viewModel.searchQuery.collectAsStateWithLifecycle()
    val hits by viewModel.searchResults.collectAsStateWithLifecycle()
    val searching by viewModel.searching.collectAsStateWithLifecycle()
    val error by viewModel.error.collectAsStateWithLifecycle()
    val adding by viewModel.adding.collectAsStateWithLifecycle()
    val reEmbedding by viewModel.reEmbedding.collectAsStateWithLifecycle()
    val embeddingModel by viewModel.embeddingModel.collectAsStateWithLifecycle()
    val suffix by viewModel.embeddingEndpointSuffix.collectAsStateWithLifecycle()
    var showAddDialog by remember { mutableStateOf(false) }
    var deleting by remember { mutableStateOf<KbDocumentEntity?>(null) }
    var embedding by remember { mutableStateOf<KbDocumentEntity?>(null) }
    val picker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri != null) viewModel.importDocument(context.contentResolver, uri)
    }
    Scaffold(topBar = { RuntimeTopBar("知识库", onBack = onBack, statusText = "本机保存 · 按需引用") }) { padding ->
        LazyColumn(
            modifier = Modifier.fillMaxSize().padding(padding),
            contentPadding = PaddingValues(horizontal = 16.dp, vertical = 12.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            item {
                ImportCard(
                    adding = adding,
                    onPick = { picker.launch(arrayOf("text/*", "application/octet-stream")) },
                    onPaste = { showAddDialog = true },
                )
            }
            item {
                OutlinedTextField(
                    value = query,
                    onValueChange = { viewModel.search(it) },
                    modifier = Modifier.fillMaxWidth(),
                    label = { Text("检索个人文档") },
                    placeholder = { Text("输入关键词或问题") },
                    leadingIcon = { RuntimeIcon(RuntimeIconName.Search, Modifier.size(20.dp)) },
                    trailingIcon = {
                        if (searching) RuntimeCircularProgressIndicator(Modifier.size(18.dp))
                        else if (query.isNotEmpty()) RuntimeIconButton(
                            onClick = { viewModel.search("") }, contentDescription = "清空检索",
                        ) { RuntimeIcon(RuntimeIconName.Close) }
                    },
                    singleLine = true,
                )
            }
            if (query.isNotBlank() && !searching && hits.isEmpty()) {
                item { Text("未找到相关片段，试试原文中的关键词。", style = MaterialTheme.typography.bodyMedium) }
            }
            items(hits, key = { "hit:${it.docId}:${it.chunkIndex}" }) { HitCard(it) }
            item { Text("文档 · ${documents.size}", style = MaterialTheme.typography.titleMedium) }
            if (documents.isEmpty()) {
                item { Text("还没有文档。导入文件或粘贴文本后，即可离线检索。") }
            }
            items(documents, key = { "doc:${it.id}" }) { doc ->
                DocumentCard(
                    doc = doc,
                    onDelete = { deleting = doc },
                    onEmbed = { embedding = doc },
                    embeddingId = reEmbedding,
                )
            }
            item {
                EmbeddingSettingsCard(
                    embeddingModel, suffix,
                    onSave = { model, endpoint ->
                        viewModel.setEmbeddingModel(model)
                        viewModel.setEmbeddingEndpointSuffix(endpoint)
                    },
                    onSemanticSearch = { viewModel.search(query, semantic = true) },
                    canSearch = !searching && query.isNotBlank() && documents.any {
                        it.isPersonalDocument() && it.status == "embedded"
                    },
                )
            }
        }
    }
    if (showAddDialog) {
        AddDocumentDialog(
            onDismiss = { showAddDialog = false },
            onAdd = { name, text ->
                viewModel.addDocument(name, text)
                showAddDialog = false
            },
            isLoading = adding,
        )
    }
    deleting?.let { doc ->
        ConfirmAction("删除文档", "删除「${doc.name}」及其 ${doc.chunkCount} 个片段？已保存的聊天引用不受影响。",
            "删除", { deleting = null }) { viewModel.removeDocument(doc.id) }
    }
    embedding?.let { doc ->
        ConfirmAction("生成向量", "将「${doc.name}」全文发送至当前配置的嵌入服务。仅本地检索无需此操作。",
            "发送并生成", { embedding = null }) { viewModel.reEmbed(doc.id) }
    }
    error?.let { message ->
        RuntimeAlertDialog(
            onDismissRequest = viewModel::clearError,
            title = { Text("操作未完成") },
            text = { Text(message) },
            confirmButton = { RuntimeTextButton(onClick = viewModel::clearError) { Text("知道了") } },
        )
    }
}

@Composable
internal fun ImportCard(adding: Boolean, onPick: () -> Unit, onPaste: () -> Unit) {
    RuntimeCard(Modifier.fillMaxWidth()) {
        Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                RuntimeButton(
                    onClick = onPick, modifier = Modifier.weight(1f), enabled = !adding,
                    contentPadding = PaddingValues(8.dp),
                ) { Text(if (adding) "保存中…" else "导入文件", maxLines = 1) }
                RuntimeOutlinedButton(
                    onClick = onPaste, modifier = Modifier.weight(1f), enabled = !adding,
                    contentPadding = PaddingValues(8.dp),
                ) { Text("粘贴文本", maxLines = 1) }
            }
            Text("UTF-8 文本或 Markdown（.txt / .md），每份最多 1 MiB。", style = MaterialTheme.typography.bodySmall)
            Text(
                "在聊天输入 @ 选择一份文档，再输入问题。只把本次问题和命中片段发送给聊天模型，原文引用随回复保存。",
                style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
    }
}

@Composable
internal fun HitCard(hit: KnowledgeHit) {
    var expanded by remember(hit) { mutableStateOf(false) }
    RuntimeCard(Modifier.fillMaxWidth(), onClick = { expanded = !expanded }) {
        Text(
            "${hit.docName} · 片段 ${hit.chunkIndex + 1}", style = MaterialTheme.typography.labelLarge,
            color = MaterialTheme.colorScheme.primary, maxLines = 2, overflow = TextOverflow.Ellipsis,
        )
        SelectionContainer {
            Text(
                hit.text, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.padding(top = 6.dp),
                maxLines = if (expanded) Int.MAX_VALUE else 4, overflow = TextOverflow.Ellipsis,
            )
        }
        RuntimeTextButton(onClick = { expanded = !expanded }) { Text(if (expanded) "收起" else "展开原文") }
    }
}

@Composable
private fun DocumentCard(doc: KbDocumentEntity, onDelete: () -> Unit, onEmbed: () -> Unit, embeddingId: String?) {
    val context = LocalContext.current
    val personal = doc.isPersonalDocument()
    val status = when {
        !personal -> "项目记录 · 不参与个人检索"
        doc.status == "embedded" -> "本地可用 · 向量需匹配当前配置"
        doc.status == "error" -> "需重新导入"
        else -> "本地可用"
    }
    RuntimeCard(Modifier.fillMaxWidth()) {
        Text(doc.name, style = MaterialTheme.typography.titleSmall, maxLines = 2, overflow = TextOverflow.Ellipsis)
        Text(
            "$status · ${doc.chunkCount} 个片段 · ${doc.id.take(8)}",
            style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.fillMaxWidth()) {
            if (personal && doc.chunkCount > 0) {
                RuntimeTextButton(onClick = {
                    val clipboard = context.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
                    clipboard.setPrimaryClip(ClipData.newPlainText("知识库引用", KnowledgeReference.token(doc.id) + " "))
                    Toast.makeText(context, "已复制，请粘贴到问题开头", Toast.LENGTH_SHORT).show()
                }) { Text("复制引用", maxLines = 1) }
                RuntimeTextButton(onClick = onEmbed, enabled = embeddingId == null) {
                    Text(if (embeddingId == doc.id) "生成中…" else "生成向量", maxLines = 1)
                }
            }
            RuntimeIconButton(onClick = onDelete, contentDescription = "删除${doc.name}") {
                RuntimeIcon(RuntimeIconName.Trash, Modifier.size(20.dp))
            }
        }
    }
}

@Composable
private fun ConfirmAction(title: String, body: String, label: String, dismiss: () -> Unit, action: () -> Unit) {
    RuntimeAlertDialog(
        onDismissRequest = dismiss,
        title = { Text(title) },
        text = { Text(body) },
        confirmButton = { RuntimeTextButton(onClick = { dismiss(); action() }) { Text(label) } },
        dismissButton = { RuntimeTextButton(onClick = dismiss) { Text("取消") } },
    )
}

package top.wkbin.tianxuan.ui.knowledge

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import top.wkbin.tianxuan.ui.components.RuntimeButton
import top.wkbin.tianxuan.ui.components.RuntimeCard
import top.wkbin.tianxuan.ui.components.RuntimeTextButton

@Composable
internal fun EmbeddingSettingsCard(
    embeddingModel: String,
    embeddingEndpointSuffix: String,
    onSave: (String, String) -> Unit,
    onSemanticSearch: () -> Unit,
    canSearch: Boolean,
) {
    var expanded by remember { mutableStateOf(false) }
    RuntimeCard(Modifier.fillMaxWidth()) {
        RuntimeTextButton(onClick = { expanded = !expanded }) {
            Text(if (expanded) "收起向量设置" else "可选：向量检索设置")
        }
        if (expanded) {
            var model by remember(embeddingModel) { mutableStateOf(embeddingModel) }
            var suffix by remember(embeddingEndpointSuffix) { mutableStateOf(embeddingEndpointSuffix) }
            val changed = model != embeddingModel || suffix != embeddingEndpointSuffix
            Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(
                    "默认仅在本机检索。生成向量会发送所选文档；语义检索会发送上方问题给当前嵌入服务。" +
                        "服务使用激活模型的地址和密钥，未激活时使用全局配置。向量不可用时仍按关键词检索。",
                    style = MaterialTheme.typography.bodySmall,
                )
                OutlinedTextField(model, { model = it }, Modifier.fillMaxWidth(),
                    label = { Text("嵌入模型名") }, singleLine = true)
                OutlinedTextField(suffix, { suffix = it }, Modifier.fillMaxWidth(),
                    label = { Text("嵌入端点后缀") }, singleLine = true)
                if (changed) {
                    RuntimeButton(
                        onClick = { onSave(model.trim(), suffix.trim()) },
                        enabled = model.isNotBlank() && suffix.isNotBlank(),
                    ) { Text("保存配置") }
                } else {
                    RuntimeButton(onClick = onSemanticSearch, enabled = canSearch) { Text("发送问题并语义检索") }
                }
            }
        }
    }
}

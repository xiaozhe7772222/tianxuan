package top.wkbin.tianxuan.ui.settings

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import java.io.IOException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import top.wkbin.tianxuan.feature.settings.R
import top.wkbin.tianxuan.ui.components.RuntimeAlertDialog
import top.wkbin.tianxuan.ui.components.RuntimeCircularProgressIndicator
import top.wkbin.tianxuan.ui.components.RuntimeTextButton

/** Show the exact bundled first-party license offline, independent of repository access. */
@Composable
internal fun TianXuanLicenseDialog(onDismiss: () -> Unit) {
    val context = LocalContext.current
    val assets = context.assets
    val paragraphs by produceState<List<String>?>(null, assets) {
        value = withContext(Dispatchers.IO) {
            try {
                assets.open("licenses/tianxuan-LICENSE").bufferedReader().use { it.readText() }
                    .split("\n\n").filter(String::isNotBlank)
            } catch (_: IOException) {
                emptyList()
            }
        }
    }
    RuntimeAlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("GNU GPLv3") },
        text = {
            val content = paragraphs
            LazyColumn(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                item { Text(stringResource(R.string.settings_license_attribution)) }
                when {
                    content == null -> item { RuntimeCircularProgressIndicator() }
                    content.isEmpty() -> item { Text(stringResource(R.string.settings_license_unavailable)) }
                    else -> items(content) { paragraph ->
                        Text(paragraph, style = MaterialTheme.typography.bodySmall)
                    }
                }
            }
        },
        confirmButton = {
            RuntimeTextButton(onClick = onDismiss) { Text(stringResource(R.string.settings_legacy_0001)) }
        },
        dismissButton = {
            RuntimeTextButton(onClick = { openBrowser(context, "$REPO_URL/blob/main/LICENSE") }) {
                Text(stringResource(R.string.settings_license_source))
            }
        },
    )
}

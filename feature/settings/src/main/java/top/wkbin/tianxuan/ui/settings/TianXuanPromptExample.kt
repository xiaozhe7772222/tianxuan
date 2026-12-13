package top.wkbin.tianxuan.ui.settings

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import top.wkbin.tianxuan.feature.settings.R
import top.wkbin.tianxuan.ui.components.RuntimeAlertDialog
import top.wkbin.tianxuan.ui.components.RuntimeTextButton

/** This is an optional starting point, not the built-in core.md or the user's saved prompt. */
@Composable
internal fun TianXuanPromptExample(onApply: (String) -> Unit) {
    var preview by remember { mutableStateOf(false) }
    RuntimeTextButton(
        onClick = { preview = true },
        contentPadding = PaddingValues(horizontal = 8.dp, vertical = 2.dp),
    ) {
        Text(
            stringResource(R.string.settings_prompt_example_preview),
            style = MaterialTheme.typography.labelSmall,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
    if (!preview) return

    // Show the literal macros, not the current user's device details. Only the confirm action writes.
    val template = stringResource(R.string.settings_prompt_example)
    // A dialog gets its own window. Resolve all labels in the same locale as the preview button.
    val title = stringResource(R.string.settings_prompt_example_title)
    val notice = stringResource(R.string.settings_prompt_example_notice)
    val cancel = stringResource(R.string.settings_prompt_example_cancel)
    val apply = stringResource(R.string.settings_prompt_example_apply)
    RuntimeAlertDialog(
        onDismissRequest = { preview = false },
        title = { Text(title) },
        text = {
            Column(
                modifier = Modifier.fillMaxWidth().heightIn(max = 420.dp).verticalScroll(rememberScrollState()),
                verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                Text(notice)
                Text(template, style = MaterialTheme.typography.bodySmall)
            }
        },
        dismissButton = {
            RuntimeTextButton(onClick = { preview = false }) {
                Text(cancel)
            }
        },
        confirmButton = {
            RuntimeTextButton(
                onClick = {
                    preview = false
                    onApply(template)
                },
            ) {
                Text(apply)
            }
        },
    )
}

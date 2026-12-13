package top.wkbin.tianxuan.ui.git

import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.res.stringResource
import top.wkbin.tianxuan.feature.git.R
import top.wkbin.tianxuan.ui.components.RuntimeAlertDialog
import top.wkbin.tianxuan.ui.components.RuntimeTextButton

/** Ask before sharing staged code with the selected model. The confirmation is project scoped. */
@Composable
internal fun rememberGitAiDraftConsent(project: String, onConfirm: () -> Unit): () -> Unit {
    var show by rememberSaveable(project) { mutableStateOf(false) }
    if (show) {
        RuntimeAlertDialog(
            onDismissRequest = { show = false },
            title = { Text(stringResource(R.string.fgit_ai_share_title)) },
            text = { Text(stringResource(R.string.fgit_ai_share_scope)) },
            dismissButton = {
                RuntimeTextButton(onClick = { show = false }) { Text(stringResource(R.string.fgit_cancel)) }
            },
            confirmButton = {
                RuntimeTextButton(onClick = { show = false; onConfirm() }) {
                    Text(stringResource(R.string.fgit_ai_share_confirm))
                }
            },
        )
    }
    return { show = true }
}

internal fun GitUiState.finishAiProposal(projectPathAtStart: String, proposal: String?, failure: String? = null): GitUiState {
    if (operation != GitOperation.AI_MESSAGE) return this
    if (projectPath != projectPathAtStart) return copy(operation = null)
    return copy(
        operation = null,
        commitMessageDraft = if (proposal != null && commitMessageDraft.isBlank()) proposal else commitMessageDraft,
        error = failure,
    )
}

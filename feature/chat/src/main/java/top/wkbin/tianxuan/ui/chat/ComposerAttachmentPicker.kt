// SPDX-License-Identifier: GPL-3.0
package top.wkbin.tianxuan.ui.chat

import android.content.ActivityNotFoundException
import android.net.Uri
import android.widget.Toast
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext
import top.wkbin.tianxuan.feature.chat.R

/** A single outstanding request, owned by the session from before Android opened the picker. */
@Composable
internal fun rememberComposerAttachmentPicker(
    owner: String,
    onPicked: (List<Uri>, Boolean, String) -> Unit,
): ((Boolean) -> Unit)? {
    val context = LocalContext.current
    var pendingOwner by rememberSaveable { mutableStateOf<String?>(null) }
    var pendingImage by rememberSaveable { mutableStateOf(false) }
    val launcher = rememberLauncherForActivityResult(ActivityResultContracts.GetMultipleContents()) { uris ->
        val original = pendingOwner
        pendingOwner = null
        if (original != null && uris.isNotEmpty()) onPicked(uris, pendingImage, original)
    }

    if (pendingOwner != null || owner.isBlank()) return null
    return { image ->
        if (pendingOwner == null) {
            pendingOwner = owner
            pendingImage = image
            try {
                launcher.launch(if (image) "image/*" else "*/*")
            } catch (e: RuntimeException) {
                pendingOwner = null
                if (e !is ActivityNotFoundException && e !is SecurityException && e !is IllegalStateException) throw e
                Toast.makeText(context, R.string.chat_picker_unavailable, Toast.LENGTH_SHORT).show()
            }
        }
    }
}

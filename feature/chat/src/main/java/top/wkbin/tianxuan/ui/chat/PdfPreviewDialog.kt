// SPDX-License-Identifier: GPL-3.0
package top.wkbin.tianxuan.ui.chat

import android.content.Context
import android.graphics.Bitmap
import androidx.compose.foundation.Image
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.DialogProperties
import androidx.compose.ui.window.SecureFlagPolicy
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.compose.LocalLifecycleOwner
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import top.wkbin.tianxuan.feature.chat.R
import top.wkbin.tianxuan.ui.components.RuntimeAlertDialog
import top.wkbin.tianxuan.ui.components.RuntimeCircularProgressIndicator
import top.wkbin.tianxuan.ui.components.RuntimeIcon
import top.wkbin.tianxuan.ui.components.RuntimeIconButton
import top.wkbin.tianxuan.ui.components.RuntimeIconName

/** Exists only inside its keyed, active draft chip. No restored pages, previews or picker grants. */
@Composable
internal fun PdfPreviewAction(
    source: PdfDraft,
    name: String,
    reader: (Context, PdfDraft) -> PdfPageReader = ::PdfPreviewClient,
) {
    var open by remember(source) { mutableStateOf(false) }
    RuntimeIconButton(
        onClick = { open = true },
        contentDescription = stringResource(R.string.chat_pdf_preview, name),
    ) {
        RuntimeIcon(RuntimeIconName.Visibility, Modifier.size(21.dp), tint = MaterialTheme.colorScheme.primary)
    }
    if (!open) return

    val context = LocalContext.current
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    val client = remember(source, lifecycle) { reader(context, source) }
    DisposableEffect(client, lifecycle) {
        val observer = LifecycleEventObserver { _, event ->
            if (event == Lifecycle.Event.ON_STOP) {
                open = false
                client.close()
            }
        }
        lifecycle.addObserver(observer)
        onDispose {
            lifecycle.removeObserver(observer)
            client.close()
        }
    }
    key(client) { PdfDialog(name, client) { open = false } }
}

@Composable
private fun PdfDialog(name: String, reader: PdfPageReader, close: () -> Unit) {
    var index by remember { mutableIntStateOf(0) }
    var page by remember(index) { mutableStateOf<PdfPage?>(null) }
    var enlarged by remember { mutableStateOf(false) }
    LaunchedEffect(index) {
        val next = reader.load(index)
        currentCoroutineContext().ensureActive()
        page = next
    }
    val shownIndex = index
    val image = page?.image
    val pages = page?.frame?.pages ?: 0
    RuntimeAlertDialog(
        onDismissRequest = close,
        modifier = Modifier.widthIn(max = 560.dp),
        properties = DialogProperties(securePolicy = SecureFlagPolicy.SecureOn),
        title = {
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                Text(
                    name, Modifier.weight(1f), style = MaterialTheme.typography.titleMedium,
                    maxLines = 1, overflow = TextOverflow.Ellipsis,
                )
                if (image != null) {
                    RuntimeIconButton(
                        onClick = { enlarged = !enlarged },
                        contentDescription = stringResource(if (enlarged) R.string.chat_pdf_fit else R.string.chat_pdf_zoom),
                    ) {
                        RuntimeIcon(if (enlarged) RuntimeIconName.Compress else RuntimeIconName.Search, Modifier.size(21.dp))
                    }
                }
            }
        },
        text = {
            key(index, enlarged) {
                Column(
                    Modifier.fillMaxWidth(),
                    verticalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    Text(
                        stringResource(R.string.chat_pdf_local),
                        style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.primary,
                    )
                    when {
                        image != null -> PdfImage(image, enlarged, stringResource(R.string.chat_pdf_page, index + 1, pages))
                        page == null -> Row(
                            horizontalArrangement = Arrangement.spacedBy(10.dp), verticalAlignment = Alignment.CenterVertically,
                        ) {
                            RuntimeCircularProgressIndicator(Modifier.size(20.dp), strokeWidth = 2.dp)
                            Text(stringResource(R.string.chat_pdf_loading, index + 1))
                        }
                        else -> Text(
                            modifier = Modifier.fillMaxWidth().verticalScroll(rememberScrollState()),
                            text = stringResource(when (page?.frame) {
                                PdfFrame.LOCKED -> R.string.chat_pdf_locked
                                PdfFrame.LIMIT -> R.string.chat_pdf_limit
                                PdfFrame.UNAVAILABLE -> R.string.chat_pdf_unavailable
                                else -> R.string.chat_pdf_invalid
                            }),
                        )
                    }
                }
            }
        },
        confirmButton = {
            Row(
                Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.End, verticalAlignment = Alignment.CenterVertically,
            ) {
                if (image != null) {
                    RuntimeIconButton(
                        onClick = { index = shownIndex - 1 }, enabled = shownIndex > 0,
                        contentDescription = stringResource(R.string.chat_pdf_previous),
                    ) { RuntimeIcon(RuntimeIconName.Back, Modifier.size(20.dp)) }
                    Text(
                        stringResource(R.string.chat_pdf_position, index + 1, pages),
                        Modifier.weight(1f).semantics { liveRegion = LiveRegionMode.Polite },
                        style = MaterialTheme.typography.labelMedium, textAlign = TextAlign.Center,
                        maxLines = 1, overflow = TextOverflow.Ellipsis,
                    )
                    RuntimeIconButton(
                        onClick = { index = shownIndex + 1 }, enabled = shownIndex + 1 < pages,
                        contentDescription = stringResource(R.string.chat_pdf_next),
                    ) { RuntimeIcon(RuntimeIconName.ChevronRight, Modifier.size(20.dp)) }
                }
                RuntimeIconButton(onClick = close, contentDescription = stringResource(R.string.chat_close)) {
                    RuntimeIcon(RuntimeIconName.Close, Modifier.size(20.dp))
                }
            }
        },
    )
}

@Composable
private fun PdfImage(image: Bitmap, enlarged: Boolean, label: String) {
    BoxWithConstraints(Modifier.fillMaxWidth()) {
        // Bound the actual Compose layout too: a very tall PDF at high density and
        // 2x zoom must still fit inside Android's integer constraint encoding.
        val aspect = image.width.toFloat() / image.height
        val maxLayout = with(LocalDensity.current) { 16_000.toDp() }
        val target = if (enlarged) maxWidth * 2 else minOf(maxWidth, maxHeight * aspect)
        val width = minOf(target, maxLayout * minOf(1f, aspect))
        Box(
            Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).horizontalScroll(rememberScrollState()),
            contentAlignment = Alignment.TopCenter,
        ) {
            Image(
                image.asImageBitmap(),
                contentDescription = label,
                modifier = Modifier.width(width).aspectRatio(aspect),
            )
        }
    }
}

package top.wkbin.tianxuan.ui.settings

import android.content.Context
import androidx.annotation.StringRes
import kotlinx.coroutines.CancellationException
import top.wkbin.tianxuan.core.tools.ModelConnectionHttpFailure
import top.wkbin.tianxuan.feature.settings.R

/** A completed probe identifies a response, not the model's capabilities. Never retain a raw error. */
internal class ModelConnectionNotice private constructor(
    val success: Boolean,
    @StringRes val messageId: Int,
    val status: Int? = null,
) {
    fun message(context: Context): String =
        if (status == null) context.getString(messageId) else context.getString(messageId, status)

    companion object {
        suspend fun probe(logFailure: (String) -> Unit, test: suspend () -> Unit): ModelConnectionNotice = try {
            test()
            ModelConnectionNotice(true, R.string.settings_legacy_0040)
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (failure: Exception) {
            // Transport errors may contain a URL or a rejected header. Do not log the throwable.
            val code = (failure as? ModelConnectionHttpFailure)?.statusCode
            logFailure(if (code == null) "Connection test failed" else "Connection test failed: HTTP $code")
            val message = when (code) {
                null -> R.string.settings_connection_generic
                401 -> R.string.settings_connection_auth
                402 -> R.string.settings_connection_billing
                403 -> R.string.settings_connection_access
                404 -> R.string.settings_connection_endpoint
                429 -> R.string.settings_connection_limit
                in 500..599 -> R.string.settings_connection_server
                else -> R.string.settings_connection_http
            }
            ModelConnectionNotice(false, message, code)
        }
    }
}

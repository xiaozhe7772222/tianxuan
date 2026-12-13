package top.wkbin.tianxuan.ui.navigation

import android.content.Context
import android.content.Intent
import android.os.Bundle
import android.view.WindowManager
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.runtime.Composable
import androidx.compose.ui.platform.LocalContext
import top.wkbin.tianxuan.ui.terminal.TerminalScreen
import top.wkbin.tianxuan.ui.terminal.GuestTerminalPage
import top.wkbin.tianxuan.ui.theme.TianXuanTheme

/** Separate, non-exported activity. No URI, extras, deep links or agent navigation targets. */
class GuestTerminalActivity : ComponentActivity() {
    companion object {
        fun open(context: Context) {
            context.startActivity(Intent(context, GuestTerminalActivity::class.java))
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        window.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
        enableEdgeToEdge()
        setContent { TianXuanTheme { GuestTerminalPage(onBack = ::finish) } }
    }
}

/** Expose the manual entry only in the full terminal, not the chat split pane. */
@Composable
internal fun StandaloneTerminal(onBack: () -> Unit, project: String) {
    val context = LocalContext.current
    TerminalScreen(onBack, project, onGuest = { GuestTerminalActivity.open(context) })
}

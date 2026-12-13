package top.wkbin.tianxuan.ui.terminal

import android.content.ClipData
import android.content.ClipboardManager
import android.graphics.Bitmap
import android.graphics.Canvas
import android.view.KeyEvent
import android.view.inputmethod.EditorInfo
import androidx.compose.material3.MaterialTheme
import androidx.compose.ui.test.assertIsEnabled
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.hasSetTextAction
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTextInput
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import java.net.InetAddress
import java.net.ServerSocket
import java.net.SocketTimeoutException

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], qualifiers = "zh-rCN-w360dp-h740dp")
class GuestTerminalPageTest {
    @get:Rule val compose = createComposeRule()

    @Test fun noEndpointTrafficWhileEditingOrCopyingAndNoRetryAfterCancelling() {
        ServerSocket(0, 1, InetAddress.getByName("127.0.0.1")).use { service ->
            compose.setContent { MaterialTheme { GuestTerminalPage(onBack = {}) } }
            val fields = compose.onAllNodes(hasSetTextAction())
            compose.onNodeWithText("生成临时公钥").assertIsNotEnabled()
            listOf("tester", service.localPort.toString(), "/home/tester/项目", "SHA256:" + "A".repeat(43)).forEachIndexed { index, text ->
                fields[index].performScrollTo().performTextInput(text)
            }
            compose.onNodeWithText("生成临时公钥").performScrollTo().performClick()
            compose.waitUntil(timeoutMillis = 5000) {
                compose.onAllNodesWithText("复制 10 分钟公钥").fetchSemanticsNodes().isNotEmpty()
            }
            compose.onNodeWithText("已授权，连接原项目").assertIsNotEnabled()
            compose.onNodeWithText("复制 10 分钟公钥").performScrollTo().performClick()
            compose.onNodeWithText("已授权，连接原项目").assertIsEnabled()
            service.soTimeout = 150
            assertThrows(SocketTimeoutException::class.java) { service.accept().close() }
            compose.onNodeWithText("已授权，连接原项目").performScrollTo().performClick()
            compose.waitForIdle()
            service.soTimeout = 3000
            service.accept().use { peer ->
                peer.soTimeout = 2000
                compose.onNodeWithText("取消").performClick()
                compose.waitForIdle()
                while (peer.getInputStream().read() != -1) { /* drain the SSH banner until close */ }
            }
            compose.onNodeWithText("生成临时公钥").assertIsEnabled()
            service.soTimeout = 150
            assertThrows(SocketTimeoutException::class.java) { service.accept().close() }
        }
    }

    @GraphicsMode(GraphicsMode.Mode.NATIVE)
    @Test fun rendererResizesAcceptsManualKeysOnlyAndIgnoresRemoteClipboardControls() {
        compose.runOnUiThread {
            val context = RuntimeEnvironment.getApplication()
            val actions = mutableListOf<ManualAction>()
            val view = GuestPtyView(context) { actions.add(it) }
            val clipboard = checkNotNull(context.getSystemService(ClipboardManager::class.java))
            clipboard.setPrimaryClip(ClipData.newPlainText("test", "unchanged"))
            view.layout(0, 0, 720, 480)
            assertTrue(actions.single() is ManualAction.Resize)
            actions.clear()
            val packet = "hello 世界\u001b[31mred\u001b[0m\u001b]52;c;d3Jvbmc=\u0007\u001b[6n".toByteArray()
            view.append(packet, packet.size)
            view.draw(Canvas(Bitmap.createBitmap(720, 480, Bitmap.Config.ARGB_8888)))
            assertEquals("unchanged", clipboard.primaryClip?.getItemAt(0)?.text)
            assertTrue(actions.isEmpty())
            val input = view.onCreateInputConnection(EditorInfo())
            assertFalse(input.commitText("unconfirmed\ncommand", 1))
            assertTrue(input.commitText("原项目", 1))
            assertTrue(input.sendKeyEvent(KeyEvent(KeyEvent.ACTION_DOWN, KeyEvent.KEYCODE_ENTER)))
            assertEquals(listOf("原项目", "\r"), actions.map { (it as ManualAction.Input).bytes.decodeToString() })
        }
    }
}

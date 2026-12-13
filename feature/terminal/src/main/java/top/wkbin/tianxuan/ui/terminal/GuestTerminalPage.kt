package top.wkbin.tianxuan.ui.terminal

import android.content.ClipData
import android.content.ClipboardManager
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext
import top.wkbin.tianxuan.runtime.guest.GuestException
import top.wkbin.tianxuan.runtime.guest.GuestFailure
import top.wkbin.tianxuan.runtime.guest.GuestLogin
import top.wkbin.tianxuan.runtime.guest.GuestTarget
import top.wkbin.tianxuan.runtime.guest.GuestTerminal
import top.wkbin.tianxuan.ui.components.RuntimeButton
import top.wkbin.tianxuan.ui.components.RuntimeCard
import top.wkbin.tianxuan.ui.components.RuntimeCircularProgressIndicator
import top.wkbin.tianxuan.ui.components.RuntimeOutlinedButton
import top.wkbin.tianxuan.ui.components.RuntimeTextButton
import top.wkbin.tianxuan.ui.components.RuntimeTopBar
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter

private enum class Phase { FORM, GENERATING, AUTHORIZING, CONNECTING, ACTIVE }

/** No remembered profiles or credential state in savedInstanceState. A fresh click is mandatory. */
@Composable
fun GuestTerminalPage(onBack: () -> Unit) {
    var phase by remember { mutableStateOf(Phase.FORM) }
    var user by remember { mutableStateOf("") }
    var port by remember { mutableStateOf("") }
    var pin by remember { mutableStateOf("") }
    var project by remember { mutableStateOf("") }
    var message by remember { mutableStateOf("") }
    var target by remember { mutableStateOf<GuestTarget?>(null) }
    var login by remember { mutableStateOf<GuestLogin?>(null) }
    var terminal by remember { mutableStateOf<GuestTerminal?>(null) }

    fun reset(status: String) {
        phase = Phase.FORM
        terminal = null
        login?.close()
        login = null
        target = null
        message = status
    }

    val cleanup = "可从普通用户的 authorized_keys 中移除本次 tianxuan 公钥行。"
    val leave = {
        reset("")
        onBack()
    }
    BackHandler(onBack = leave)
    DisposableEffect(Unit) { onDispose { login?.close() } }
    LaunchedEffect(phase) {
        when (phase) {
            Phase.GENERATING -> {
                var pending: GuestLogin? = null
                try {
                    withContext(Dispatchers.IO) { pending = GuestLogin.generate() }
                    login = checkNotNull(pending)
                    pending = null
                    phase = Phase.AUTHORIZING
                } catch (e: CancellationException) {
                    throw e
                } catch (_: Exception) {
                    reset("本机无法生成临时 ECDSA 公钥，未尝试连接。")
                } finally {
                    pending?.close()
                }
            }
            Phase.AUTHORIZING -> {
                val bound = checkNotNull(login)
                while (Instant.now().isBefore(bound.expiresAt)) delay(1000)
                reset("公钥已过期，请重新生成。$cleanup")
            }
            Phase.CONNECTING -> {
                val bound = checkNotNull(login)
                val address = checkNotNull(target)
                try {
                    terminal = withContext(Dispatchers.IO) { bound.connect(address) }
                    phase = Phase.ACTIVE
                } catch (e: CancellationException) {
                    throw e
                } catch (e: GuestException) {
                    reset(guestMessage(e.reason) + cleanup)
                } catch (_: Exception) {
                    reset("本次连接已关闭。$cleanup")
                }
            }
            else -> Unit
        }
    }

    Scaffold(
        topBar = {
            RuntimeTopBar(
                title = "DroidSpaces",
                statusText = if (terminal == null) "本机 SSH · 不导入" else "手动终端 · UID ${terminal?.uid}",
                onBack = leave,
            ) {
                if (phase != Phase.FORM) {
                    RuntimeTextButton(onClick = { reset("本次连接已关闭。$cleanup") }) {
                        Text(if (terminal == null) "取消" else "断开")
                    }
                }
            }
        },
    ) { padding ->
        val page = Modifier.fillMaxSize().padding(padding).imePadding()
        val linked = terminal
        if (linked != null) {
            GuestConsole(linked, page) { reset("终端已断开，未停止容器。$cleanup") }
        } else {
            Box(page, contentAlignment = Alignment.TopCenter) {
                Column(
                    Modifier.widthIn(max = 620.dp).fillMaxWidth()
                        .verticalScroll(rememberScrollState()).padding(horizontal = 20.dp, vertical = 12.dp),
                    verticalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    if (message.isNotBlank()) Text(message, color = MaterialTheme.colorScheme.primary)
                    when (phase) {
                        Phase.FORM -> {
                            Text("在原项目打开新终端", style = MaterialTheme.typography.titleLarge)
                            Text(
                                "仅连接已运行容器的本机 OpenSSH（127.0.0.1）。不安装系统，不接管原会话，也不交给 Agent。请使用普通开发账号。",
                                style = MaterialTheme.typography.bodyMedium,
                            )
                            GuestField("普通用户名", user, "dev") { user = it.take(32) }
                            GuestField("本机端口", port, "例：22022", numeric = true) { port = it.take(5) }
                            GuestField("原项目绝对路径", project, "/home/dev/my-app") { project = it.take(512) }
                            GuestField("ECDSA P-256 主机指纹", pin, "SHA256:…") { pin = it.take(128) }
                            Text(
                                "请从容器本身核对主机指纹，只填 SHA256: 开头的部分。需支持 PTY 和 /usr/bin/setpriv。此步不联网。",
                                style = MaterialTheme.typography.bodySmall,
                            )
                            RuntimeButton(
                                onClick = {
                                    try {
                                        target = GuestTarget(user, port.toIntOrNull() ?: -1, pin.trim(), project)
                                        message = ""
                                        phase = Phase.GENERATING
                                    } catch (e: GuestException) {
                                        message = guestMessage(e.reason)
                                    }
                                },
                                modifier = Modifier.fillMaxWidth(),
                                enabled = listOf(user, port, pin, project).all { it.isNotBlank() },
                            ) { Text("生成临时公钥") }
                        }
                        Phase.AUTHORIZING -> PairGuest(checkNotNull(login), checkNotNull(target)) {
                            phase = Phase.CONNECTING
                        }
                        else -> {
                            RuntimeCircularProgressIndicator()
                            Text(if (phase == Phase.GENERATING) "正在本机生成公钥" else "正在核对主机、账号和原项目路径")
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun PairGuest(login: GuestLogin, target: GuestTarget, onConnect: () -> Unit) {
    val context = LocalContext.current
    var copied by remember { mutableStateOf(false) }
    val expiry = DateTimeFormatter.ofPattern("HH:mm:ss").withZone(ZoneId.systemDefault()).format(login.expiresAt)
    Text("在原容器中授权", style = MaterialTheme.typography.titleLarge)
    RuntimeCard(modifier = Modifier.fillMaxWidth()) {
        Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
            Text("${target.user}@127.0.0.1:${target.port}", fontFamily = FontFamily.Monospace)
            Text(target.project, style = MaterialTheme.typography.bodyMedium)
            Text(target.fingerprint, style = MaterialTheme.typography.bodySmall, fontFamily = FontFamily.Monospace)
        }
    }
    Text("将复制的公钥整行追加到该用户的 ~/.ssh/authorized_keys，保留原有行。只复制公钥，不需要密码或私钥。")
    RuntimeOutlinedButton(
        modifier = Modifier.fillMaxWidth(),
        onClick = {
            val clipboard = context.getSystemService(ClipboardManager::class.java)
            if (clipboard != null) {
                clipboard.setPrimaryClip(ClipData.newPlainText("TianXuan public key", login.authorizedKey))
                copied = true
            }
        },
    ) { Text(if (copied) "已复制公钥 · 再次复制" else "复制 10 分钟公钥", maxLines = 1, overflow = TextOverflow.Ellipsis) }
    Text(
        "仅本次连接可用，最晚 $expiry 前登录。断开或失败需重新授权。用后请移除本次 tianxuan 公钥行；删除公钥不会中断已登录的终端。",
        style = MaterialTheme.typography.bodySmall,
    )
    Text("终端以该用户身份直接操作原文件，权限不限于起始目录。返回即断开，容器继续运行。")
    RuntimeButton(onClick = onConnect, enabled = copied, modifier = Modifier.fillMaxWidth()) { Text("已授权，连接原项目") }
}

@Composable
private fun GuestField(label: String, value: String, example: String, numeric: Boolean = false, change: (String) -> Unit) {
    OutlinedTextField(
        value = value,
        onValueChange = change,
        modifier = Modifier.fillMaxWidth(),
        singleLine = true,
        label = { Text(label) },
        placeholder = { Text(example) },
        keyboardOptions = KeyboardOptions(
            autoCorrectEnabled = false,
            keyboardType = if (numeric) KeyboardType.Number else KeyboardType.Text,
        ),
    )
}

internal fun guestMessage(reason: GuestFailure): String = when (reason) {
    GuestFailure.USER -> "请使用普通用户（UID 1000 至 60000），英文小写或下划线开头。"
    GuestFailure.PORT -> "请输入 1024 至 65535 之间的本机端口。"
    GuestFailure.FINGERPRINT -> "请填写完整的 SHA256 主机指纹，不要输入密钥。"
    GuestFailure.PROJECT -> "请用 pwd -P 核对原项目绝对路径，不含软链接、末尾斜杠或特殊符号。"
    GuestFailure.PIN -> "主机指纹不匹配，已在认证前中止。请在原容器核实，不要盲目接受新指纹。"
    GuestFailure.AUTH -> "未通过公钥认证。请核实账号和临时公钥授权。"
    GuestFailure.CHECK -> "未能确认普通用户或项目目录。请检查 PTY 和 /usr/bin/setpriv。"
    GuestFailure.UNREACHABLE -> "未连到兼容的本机 SSH 服务。请核对 Host 网络、端口和 ECDSA P-256 主机密钥。"
    GuestFailure.TIMEOUT -> "本机 SSH 连接超时。"
    GuestFailure.EXPIRED -> "临时公钥已过期，请重新生成。"
    GuestFailure.CLOSED -> "本次连接已关闭。"
}

package top.wkbin.tianxuan.ui.onboarding

import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.unit.Density
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import top.wkbin.tianxuan.core.model.DistributionTransfer
import top.wkbin.tianxuan.core.model.RuntimeState
import top.wkbin.tianxuan.core.model.TransferPhase

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], qualifiers = "zh-rCN-w320dp-h760dp")
class SetupProgressCardTest {
    @get:Rule val compose = createComposeRule()

    private val transfer = DistributionTransfer("Ubuntu", TransferPhase.DOWNLOADING, 2097152, 89128960)
    private var state by mutableStateOf(
        RuntimeState.Initializing("下载 Ubuntu", .213f, "2.0 MiB / 85.0 MiB", transfer),
    )

    private fun display() {
        compose.setContent {
            CompositionLocalProvider(LocalDensity provides Density(LocalDensity.current.density, 2f)) {
                MaterialTheme { SetupProgressCard(state) }
            }
        }
    }

    private fun progress() = compose.onNode(
        SemanticsMatcher.keyIsDefined(SemanticsProperties.ProgressBarRangeInfo),
    ).fetchSemanticsNode().config[SemanticsProperties.ProgressBarRangeInfo]

    @Test fun byteLabelBarAndAccessibleProgressAgreeAcrossRetries() {
        display()
        compose.onNodeWithText("下载 Ubuntu").assertIsDisplayed()
        compose.onNodeWithText("2%").assertIsDisplayed()
        compose.onNodeWithText("21%").assertDoesNotExist()
        compose.onNodeWithText("2.0 MiB / 85.0 MiB").assertIsDisplayed()
        assertEquals(2f / 85, progress().current, .000001f)
        compose.runOnIdle {
            state = state.copy(transfer = transfer.copy(totalBytes = null), detail = "2.0 MiB")
        }
        compose.onNodeWithText("2%").assertDoesNotExist()
        compose.onNodeWithText("已接收 2.0 MiB · 总大小未知").assertIsDisplayed()
        assertEquals(ProgressBarRangeInfo.Indeterminate, progress())
        compose.runOnIdle {
            state = state.copy(transfer = transfer.copy(phase = TransferPhase.EXTRACTING), detail = null)
        }
        compose.onNodeWithText("解压并校验 Ubuntu").assertIsDisplayed()
        compose.onNodeWithText("2.0 MiB", substring = true).assertDoesNotExist()
        assertEquals(ProgressBarRangeInfo.Indeterminate, progress())
    }

    @Test @Config(qualifiers = "en-rUS-w320dp-h760dp")
    fun launchPhasesStayLocalizedAndDoNotExposeWeightedPercent() {
        display()
        compose.onNodeWithText("Downloading Ubuntu").assertIsDisplayed()
        compose.runOnIdle {
            state = state.copy(transfer = transfer.copy(phase = TransferPhase.CONNECTING), detail = null)
        }
        compose.onNodeWithText("Connecting to the Ubuntu mirror").assertIsDisplayed()
        assertEquals(ProgressBarRangeInfo.Indeterminate, progress())
        compose.runOnIdle { state = RuntimeState.Initializing("runHealthCheck", .95f) }
        compose.onNodeWithText("Checking the environment").assertIsDisplayed()
        compose.onNodeWithText("95%").assertDoesNotExist()
        assertEquals(ProgressBarRangeInfo.Indeterminate, progress())
    }

    @Test fun archivePickerIncludesDocumentProviderAliasesForZstdAndTar() {
        val mimes = rootfsArchiveMimeTypes().toSet()
        assertTrue(mimes.containsAll(listOf("application/zstd", "application/x-zstd", "application/x-compressed-tar")))
        assertTrue(mimes.containsAll(listOf("application/x-xz", "application/gzip", "application/x-tar")))
    }
}

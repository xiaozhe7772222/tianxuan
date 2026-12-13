package top.wkbin.tianxuan.runtime

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.yield
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import top.wkbin.tianxuan.core.model.TransferPhase
import top.wkbin.tianxuan.runtime.rootfs.LayerTransfer

class DistributionProgressTest {
    private val mib = 1024L * 1024L

    @Test fun firstRunReportsImageBytesNotWeightedSetupPercent() {
        val state = DownloadProgress(2 * mib, 85 * mib).initialization("Ubuntu", .2f, .55f)
        assertEquals(21, (100 * state.progress).toInt())
        assertEquals(2, state.transfer?.percent)
        assertEquals(2f / 85, state.transfer!!.fraction!!, .000001f)
        assertEquals("2.0 MiB / 85.0 MiB", state.detail)
    }

    @Test fun unknownTotalsAndInconsistentLengthsDoNotFabricatePercentages() {
        for (total in listOf(null, 0L, -1L, 1000L)) {
            val state = DownloadProgress(2048, total).initialization("Debian", .1f, .65f)
            assertEquals(.1f, state.progress, 0f)
            val transfer = requireNotNull(state.transfer)
            assertNull(transfer.fraction)
            assertNull(transfer.percent)
            assertEquals("2.0 KiB", state.detail)
        }
    }

    @Test fun finalByteIsRequiredForOneHundredPercent() {
        for (size in listOf(85 * mib, Long.MAX_VALUE)) {
            val before = requireNotNull(DownloadProgress(size - 1, size).initialization("Ubuntu", .2f, .55f).transfer)
            assertEquals(99, before.percent)
            assertTrue(before.fraction!! < 1f)
            val complete = requireNotNull(DownloadProgress(size, size).initialization("Ubuntu", .2f, .55f).transfer)
            assertEquals(100, complete.percent)
            assertEquals(1f, complete.fraction!!, 0f)
        }
    }

    @Test fun unpackAndMirrorRetryClearCompletedImage() {
        val unpack = DownloadProgress.extracting().initialization("Linux", .2f, .55f)
        val retry = DownloadProgress.connecting().initialization("Linux", .2f, .55f)
        assertEquals(TransferPhase.EXTRACTING, unpack.transfer!!.phase)
        assertEquals(TransferPhase.CONNECTING, retry.transfer!!.phase)
        assertEquals(.75f, unpack.progress, .00001f)
        assertEquals(.2f, retry.progress, .00001f)
        for (state in listOf(unpack, retry)) {
            val transfer = requireNotNull(state.transfer)
            assertNull(transfer.fraction)
            assertNull(transfer.percent)
            assertNull(state.detail)
        }
    }

    @Test fun incompleteOrOverflowingManifestKeepsProgressIndeterminate() = runBlocking {
        for (sizes in listOf(listOf(16L, null), listOf(16L, -1L), listOf(Long.MAX_VALUE, 16L))) {
            val reports = mutableListOf<DownloadProgress>()
            val transfer = LayerTransfer(sizes) { reports.add(it) }
            transfer.report(0, 16L)
            assertNull(reports.single().totalBytes)
            assertNull(reports.single().fraction)
        }
    }

    @Test fun independentWorkersCacheAndRestartUseSerializedSnapshots() = runBlocking {
        val reports = mutableListOf<Long>()
        val transfer = LayerTransfer(listOf(100L, 100L, 100L)) { yield(); reports.add(it.downloadedBytes) }
        transfer.report(0, 100L)
        transfer.report(0, 100L)
        coroutineScope {
            for (index in 1..2) launch(Dispatchers.Default) {
                for (n in 1L..100) transfer.report(index, n)
            }
        }
        assertEquals((100L..300L).toList(), reports)
        transfer.report(1, 2L)
        assertEquals(202L, reports.last())
    }
}

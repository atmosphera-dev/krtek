package net.mullvad.mullvadvpn.feature.lansharing.impl

import kotlinx.coroutines.flow.MutableStateFlow
import net.mullvad.mullvadvpn.lib.model.HomeImportError

/** Shows the progress of a scan, and hands over the text of a whole series or of any other code. */
internal class HomeImportScan(
    private val editor: MutableStateFlow<HomeTunnelEditor?>,
    private val onText: (HomeTunnelEditor.Import, String) -> Unit,
) {
    private val series = HomeQrSeries()

    fun read(input: HomeTunnelEditor.Import, code: String) {
        // The camera can still deliver a code that it read before it stopped.
        if (!input.canScan) return
        when (val read = series.read(code)) {
            HomeQrRead.NotSeries -> {
                series.clear()
                finish(input.copy(scan = null), code)
            }
            is HomeQrRead.Part ->
                editor.value = input.copy(scan = HomeScanProgress(read.read, read.total))
            is HomeQrRead.DifferentSeries ->
                editor.value =
                    input.copy(scan = HomeScanProgress(read.read, read.total, differentLink = true))
            is HomeQrRead.Complete ->
                finish(input.copy(scan = HomeScanProgress(read.total, read.total)), read.text)
            HomeQrRead.Damaged ->
                editor.value = input.copy(scan = null, failure = HomeImportError.LinkDamaged)
        }
    }

    fun clear() = series.clear()

    private fun finish(input: HomeTunnelEditor.Import, text: String) {
        editor.value = input
        onText(input, text)
    }
}

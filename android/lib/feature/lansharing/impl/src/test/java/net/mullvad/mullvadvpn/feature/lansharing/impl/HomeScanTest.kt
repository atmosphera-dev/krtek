package net.mullvad.mullvadvpn.feature.lansharing.impl

import android.util.Size
import io.mockk.every
import io.mockk.mockk
import java.util.UUID
import kotlin.test.assertEquals
import org.junit.jupiter.api.Test

class HomeScanTest {
    private val start = HomeTunnelEditor.Import(UUID.randomUUID(), HomeImportMode.Scan)

    @Test
    fun `ensure every step of a scan has its text`() {
        val next = start.copy(scan = HomeScanProgress(2, 5))
        val different = start.copy(scan = HomeScanProgress(1, 3, differentLink = true))
        val complete = start.copy(scan = HomeScanProgress(5, 5), previewLoading = true)
        val texts =
            mapOf(
                start to "Point the camera at a WireGuard or Amnezia QR code.",
                next to "Scanned 2 of 5. Hold still for the next code.",
                different to
                    "This is a different link. Scanned 1 of 3. Hold still for the next code.",
                complete to "Scanned 5 of 5. Reading configuration...",
                start.copy(previewLoading = true) to "Reading configuration...",
            )
        assertEquals(texts, texts.mapValues { (editor, _) -> editor.englishScanText() })
        assertEquals(R.string.home_tunnel_camera_unavailable, scanMessage(next, true))
    }

    @Test
    fun `ensure sizes that are large enough for a dense code go first`() {
        val small = size(640, 480)
        val square = size(1088, 1088)
        val large = size(1280, 960)
        val exact = size(1280, 720)
        assertEquals(
            listOf(large, exact, small, square),
            largeEnoughFirst(listOf(small, large, square, exact)),
        )
        assertEquals(listOf(square, small), largeEnoughFirst(listOf(square, small)))
    }

    private fun size(width: Int, height: Int) =
        mockk<Size> {
            every { this@mockk.width } returns width
            every { this@mockk.height } returns height
        }
}

internal fun HomeTunnelEditor.Import.englishScanText(): String =
    englishText(scanMessage(this, cameraFailed = false)).format(scan?.read, scan?.total)

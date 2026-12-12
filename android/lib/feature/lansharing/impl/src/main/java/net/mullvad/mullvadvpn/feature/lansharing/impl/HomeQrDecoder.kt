package net.mullvad.mullvadvpn.feature.lansharing.impl

import com.google.zxing.BinaryBitmap
import com.google.zxing.PlanarYUVLuminanceSource
import com.google.zxing.ReaderException
import com.google.zxing.common.HybridBinarizer
import com.google.zxing.qrcode.QRCodeReader
import java.nio.ByteBuffer

internal class HomeQrDecoder {
    private val reader = QRCodeReader()

    // ImageAnalysis supplies YUV_420_888: Y has pixel stride one but can have row padding.
    fun decode(luma: ByteBuffer, stride: Int, width: Int, height: Int): String? {
        val input = luma.duplicate()
        val start = input.position()
        val contiguous = ByteArray(width * height)
        return try {
            for (row in 0 until height) {
                input.position(start + row * stride)
                input.get(contiguous, row * width, width)
            }
            val source =
                PlanarYUVLuminanceSource(contiguous, width, height, 0, 0, width, height, false)
            reader.decode(BinaryBitmap(HybridBinarizer(source))).text
        } catch (_: ReaderException) {
            null // Most frames contain no readable QR code.
        } finally {
            contiguous.fill(0)
        }
    }
}

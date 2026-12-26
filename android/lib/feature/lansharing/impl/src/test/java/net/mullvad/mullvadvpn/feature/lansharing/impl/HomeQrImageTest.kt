package net.mullvad.mullvadvpn.feature.lansharing.impl

import com.google.zxing.BarcodeFormat
import com.google.zxing.EncodeHintType
import com.google.zxing.common.BitMatrix
import com.google.zxing.qrcode.QRCodeWriter
import com.google.zxing.qrcode.decoder.ErrorCorrectionLevel
import java.nio.ByteBuffer
import kotlin.math.cos
import kotlin.math.floor
import kotlin.math.sin
import kotlin.test.assertEquals
import kotlin.test.assertIs
import org.junit.jupiter.api.Test

/** Reads pictures of a series, at the size and with the row padding of the camera's analysis. */
class HomeQrImageTest {
    private val payload = payload(5 * 850 - 100)
    private val codes = amneziaSeries(payload)
    private val decoder = HomeQrDecoder()

    @Test
    fun `ensure a series is read from upright and turned pictures`() {
        for (degrees in listOf(0, 90, -7, 30)) {
            val reads = codes.map { read(draw(it), degrees).orEmpty() }
            assertEquals(codes, reads, "$degrees degrees")
            val series = HomeQrSeries()
            val results = reads.map(series::read)
            assertEquals((1..4).map { HomeQrRead.Part(it, 5) }, results.dropLast(1))
            assertEquals(vpnLink(payload), assertIs<HomeQrRead.Complete>(results.last()).text)
        }
    }

    /**
     * The camera sees a code for a second, in many pictures that differ a little. One of them has
     * to be readable: at a few exact sizes the decoder counts the squares of such a dense code
     * wrongly.
     */
    private fun read(code: BitMatrix, degrees: Int): String? =
        CODE_PIXELS.firstNotNullOfOrNull { pixels ->
            decoder.decode(picture(code, degrees, pixels), STRIDE, WIDTH, HEIGHT)
        }

    /** Like Amnezia, with the lowest error correction. */
    private fun draw(code: String): BitMatrix =
        QRCodeWriter()
            .encode(
                code,
                BarcodeFormat.QR_CODE,
                0,
                0,
                mapOf(EncodeHintType.ERROR_CORRECTION to ErrorCorrectionLevel.L),
            )

    /**
     * The code turned around the middle of the picture, with gray where a pixel has both colors.
     */
    private fun picture(code: BitMatrix, degrees: Int, pixels: Int): ByteBuffer {
        val angle = Math.toRadians(degrees.toDouble())
        val scale = code.width.toDouble() / pixels
        fun dark(x: Double, y: Double): Boolean {
            val right = x - WIDTH / 2
            val down = y - HEIGHT / 2
            val column = floor((right * cos(angle) + down * sin(angle)) * scale + code.width / 2.0)
            val row = floor((down * cos(angle) - right * sin(angle)) * scale + code.width / 2.0)
            val inside = column >= 0 && row >= 0 && column < code.width && row < code.width
            return inside && code.get(column.toInt(), row.toInt())
        }
        val steps = listOf(0.25, 0.75)
        val luma = ByteBuffer.allocate(STRIDE * HEIGHT)
        for (y in 0 until HEIGHT) {
            for (x in 0 until WIDTH) {
                val parts = steps.sumOf { down ->
                    steps.count { right -> dark(x + right, y + down) }
                }
                luma.put(y * STRIDE + x, (WHITE - parts * SHADE).toByte())
            }
        }
        return luma
    }

    private companion object {
        val CODE_PIXELS = listOf(680, 690, 700, 710)
        const val WIDTH = 1280
        const val HEIGHT = 960
        const val STRIDE = WIDTH + 64
        const val WHITE = 230
        const val SHADE = 50
    }
}

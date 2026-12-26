package net.mullvad.mullvadvpn.feature.lansharing.impl

import java.nio.ByteBuffer
import java.util.Base64
import kotlin.random.Random
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertIs
import kotlin.test.assertTrue
import net.mullvad.mullvadvpn.lib.model.MAX_HOME_IMPORT_BYTES
import org.junit.jupiter.api.Test

class HomeQrSeriesTest {
    private val series = HomeQrSeries()

    @Test
    fun `ensure every number of parts gives the exact link in any order and with repeats`() {
        for (count in 1..78) {
            val payload = payload(count * 850 - count, seed = count)
            val codes = amneziaSeries(payload)
            assertEquals(count, codes.size)
            val shuffled = codes.shuffled(Random(count))
            for (order in
                listOf(codes, codes.reversed(), shuffled, shuffled.flatMap { listOf(it, it) })) {
                val done = scan(order)
                assertEquals(vpnLink(payload), done.text)
                assertEquals(count, done.total)
            }
        }
    }

    @Test
    fun `ensure sizes around the end of a part give the exact link`() {
        for (size in listOf(1, 2, 849, 850, 851, 1700, 1701)) {
            val payload = payload(size)
            assertEquals(vpnLink(payload), scan(amneziaSeries(payload)).text)
        }
    }

    @Test
    fun `ensure the largest link can be scanned as a payload and as text`() {
        val payload = payload((MAX_HOME_IMPORT_BYTES - "vpn://".length) / 4 * 3 + 1)
        val link = vpnLink(payload)
        assertEquals(MAX_HOME_IMPORT_BYTES, link.length)
        val asPayload = amneziaSeries(payload)
        val asText = amneziaSeries(link.toByteArray())
        assertEquals(58 to 78, asPayload.size to asText.size)
        assertEquals(link, scan(asPayload).text)
        assertEquals(link, scan(asText).text)
    }

    @Test
    fun `ensure text in a series stays as it is and a link gets its scheme back`() {
        val key = "AAAA_w-" + "x".repeat(2000)
        assertEquals("vpn://$key", scan(amneziaSeries(key.toByteArray())).text)
        assertEquals("vpn://$key==", scan(amneziaSeries("$key==".toByteArray())).text)
        for (text in listOf("vpn://$key", "[Interface]\nPrivateKey = \u00e9\n".repeat(60))) {
            assertEquals(text, scan(amneziaSeries(text.toByteArray())).text)
        }
    }

    @Test
    fun `ensure progress counts each code once`() {
        val codes = amneziaSeries(payload(2000))
        assertEquals(HomeQrRead.Part(1, 3), series.read(codes[2]))
        assertEquals(HomeQrRead.Part(1, 3), series.read(codes[2]))
        assertEquals(HomeQrRead.Part(2, 3), series.read(codes[0]))
        assertEquals(HomeQrRead.Part(2, 3), series.read(codes[2]))
        assertIs<HomeQrRead.Complete>(series.read(codes[1]))
    }

    @Test
    fun `ensure another count starts again and keeps saying so until the next code`() {
        val other = payload(2000, seed = 2)
        val codes = amneziaSeries(other)
        series.read(amneziaSeries(payload(4000)).first())
        assertEquals(HomeQrRead.DifferentSeries(1, 3), series.read(codes[0]))
        assertEquals(HomeQrRead.DifferentSeries(1, 3), series.read(codes[0]))
        assertEquals(HomeQrRead.Part(2, 3), series.read(codes[1]))
        assertEquals(vpnLink(other), assertIs<HomeQrRead.Complete>(series.read(codes[2])).text)
    }

    @Test
    fun `ensure other bytes for a part that was read start again`() {
        val first = amneziaSeries(payload(2000, seed = 1))
        val second = amneziaSeries(payload(2000, seed = 2))
        series.read(first[0])
        series.read(first[1])
        assertEquals(HomeQrRead.DifferentSeries(1, 3), series.read(second[1]))
        assertEquals(HomeQrRead.Part(2, 3), series.read(second[2]))
        assertEquals(
            vpnLink(payload(2000, seed = 2)),
            assertIs<HomeQrRead.Complete>(series.read(second[0])).text,
        )
    }

    @Test
    fun `ensure a mix that cannot be noticed is still handed over as a link`() {
        val first = amneziaSeries(payload(1500, seed = 1))
        val second = amneziaSeries(payload(1500, seed = 2))
        val mixed = scan(listOf(first[0], second[1])).text
        assertTrue(mixed.startsWith("vpn://"))
        assertFalse(mixed == vpnLink(payload(1500, seed = 1)))
        assertFalse(mixed == vpnLink(payload(1500, seed = 2)))
    }

    @Test
    fun `ensure malformed parts are damaged and end the series`() {
        val part = ByteArray(10) { 1 }
        val damaged =
            mapOf(
                "no parts" to code(0, 0, part),
                "too many parts" to code(79, 0, part),
                "index after the last part" to code(3, 3, part),
                "length too small" to code(3, 1, part, length = 9),
                "length too large" to code(3, 1, part, length = 11),
                "negative length" to code(3, 1, part, length = -1),
                "huge length" to code(3, 1, part, length = Int.MAX_VALUE),
                "empty part" to code(3, 1, ByteArray(0)),
                "part too large" to code(3, 1, ByteArray(851)),
                "far too large" to code(3, 1, ByteArray(100_000)),
                "header cut off" to code(3, 1, part).take(8),
                "end cut off" to code(3, 1, part).dropLast(4),
                "other characters" to code(3, 1, part) + "!",
            )
        for ((name, text) in damaged) {
            val codes = amneziaSeries(payload(2000))
            assertEquals(HomeQrRead.Part(1, 3), series.read(codes[0]), name)
            assertEquals(HomeQrRead.Damaged, series.read(text), name)
            assertEquals(HomeQrRead.Part(1, 3), series.read(codes[1]), name)
            series.clear()
        }
    }

    @Test
    fun `ensure other codes are not a series and leave the parts alone`() {
        val codes = amneziaSeries(payload(1500))
        series.read(codes[0])
        val others =
            listOf(
                "",
                "B",
                "B8",
                "B8A",
                "[Interface]\nPrivateKey = x",
                "vpn://AAAA",
                "WIFI:S:a;;",
                "B9AB",
                "B8==",
                "B8A=",
                "\uD83D\uDE00\uD83D\uDE00",
            )
        for (text in others) assertEquals(HomeQrRead.NotSeries, series.read(text), text)
        assertIs<HomeQrRead.Complete>(series.read(codes[1]))
    }

    @Test
    fun `ensure random text never throws`() {
        val random = Random(7)
        val valid = amneziaSeries(payload(2500))
        repeat(20_000) {
            val text =
                when (it % 3) {
                    0 -> String(CharArray(random.nextInt(40)) { random.nextInt(0x10000).toChar() })
                    1 -> "B8" + base64(random.nextBytes(random.nextInt(30)))
                    else ->
                        valid
                            .random(random)
                            .toCharArray()
                            .also { chars ->
                                chars[random.nextInt(chars.size)] = random.nextInt(128).toChar()
                            }
                            .concatToString()
                }
            series.read(text)
        }
    }

    @Test
    fun `ensure a cleared series starts again`() {
        val codes = amneziaSeries(payload(1500))
        series.read(codes[0])
        series.clear()
        assertEquals(HomeQrRead.Part(1, 2), series.read(codes[1]))
        assertIs<HomeQrRead.Complete>(series.read(codes[0]))
        assertEquals(HomeQrRead.Part(1, 2), series.read(codes[0]))
    }

    @Test
    fun `ensure debug text has no part of the link`() {
        val done = scan(amneziaSeries("vpn://secret".toByteArray()))
        assertEquals("HomeQrRead.Complete(total=1)", done.toString())
    }

    private fun scan(codes: List<String>): HomeQrRead.Complete {
        val reads = codes.map(series::read)
        series.clear()
        return reads.filterIsInstance<HomeQrRead.Complete>().first()
    }
}

/** The payload of a connection: like Qt's compression, it starts with a size below 16 MiB. */
internal fun payload(size: Int, seed: Int = 1): ByteArray =
    Random(seed).nextBytes(size).also { it[0] = 0 }

internal fun vpnLink(payload: ByteArray) = "vpn://" + base64(payload)

/** The texts of the codes that Amnezia's `generateQrCodeImageSeries` draws. */
internal fun amneziaSeries(data: ByteArray): List<String> {
    val chunks = data.toList().chunked(850)
    return chunks.mapIndexed { index, part -> code(chunks.size, index, part.toByteArray()) }
}

private fun code(count: Int, index: Int, part: ByteArray, length: Int = part.size) =
    base64(
        ByteBuffer.allocate(8 + part.size)
            .putShort(1984)
            .put(count.toByte())
            .put(index.toByte())
            .putInt(length)
            .put(part)
            .array()
    )

private fun base64(bytes: ByteArray) = Base64.getUrlEncoder().withoutPadding().encodeToString(bytes)

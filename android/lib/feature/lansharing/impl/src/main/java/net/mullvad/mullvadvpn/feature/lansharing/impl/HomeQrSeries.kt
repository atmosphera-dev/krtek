package net.mullvad.mullvadvpn.feature.lansharing.impl

import java.nio.ByteBuffer
import java.util.Base64

/** What one more code means for a series. */
internal sealed interface HomeQrRead {
    data object NotSeries : HomeQrRead

    data class Part(val read: Int, val total: Int) : HomeQrRead

    /** The code belongs to another link, which starts again with it. */
    data class DifferentSeries(val read: Int, val total: Int) : HomeQrRead

    class Complete(val text: String, val total: Int) : HomeQrRead {
        override fun toString() = "HomeQrRead.Complete(total=$total)"
    }

    data object Damaged : HomeQrRead
}

/**
 * Collects a link that Amnezia shows as a series of QR codes, in any order. Each code is Base64url
 * of a header and a part of the link. The parts hold credentials, so they are wiped once they are
 * joined or given up.
 */
internal class HomeQrSeries {
    private var parts = emptyArray<ByteArray?>()
    private var last: HomeQrRead = HomeQrRead.NotSeries

    fun read(text: String): HomeQrRead =
        when {
            !startsLikeSeries(text) -> HomeQrRead.NotSeries
            text.length > MAX_CODE_CHARS -> damaged()
            else -> readPart(text)?.let(::add) ?: damaged()
        }

    fun clear() {
        parts.forEach { it?.fill(0) }
        parts = emptyArray()
        last = HomeQrRead.NotSeries
    }

    private fun add(part: HomeQrPart): HomeQrRead {
        val known = parts.getOrNull(part.index)
        // The camera reads the same code many times, which must not replace what was said about it.
        if (parts.size == part.count && known.contentEquals(part.bytes)) {
            part.bytes.fill(0)
            return last
        }
        val different = parts.isNotEmpty() && (parts.size != part.count || known != null)
        if (different) clear()
        if (parts.isEmpty()) parts = arrayOfNulls(part.count)
        parts[part.index] = part.bytes
        val read = parts.count { it != null }
        return if (read == part.count) complete()
        else progress(read, part.count, different).also { last = it }
    }

    private fun progress(read: Int, total: Int, different: Boolean): HomeQrRead =
        if (different) HomeQrRead.DifferentSeries(read, total) else HomeQrRead.Part(read, total)

    private fun damaged(): HomeQrRead {
        clear()
        return HomeQrRead.Damaged
    }

    private fun complete(): HomeQrRead.Complete {
        val link = ByteBuffer.allocate(parts.sumOf { it?.size ?: 0 })
        parts.forEach { part -> part?.let { link.put(it) } }
        val total = parts.size
        clear()
        val text = seriesText(link.array())
        link.array().fill(0)
        return HomeQrRead.Complete(text, total)
    }
}

private class HomeQrPart(val count: Int, val index: Int, val bytes: ByteArray)

/** Whether a code starts with the mark of a series. */
private fun startsLikeSeries(text: String): Boolean {
    val start = if (text.length < MARK_CHARS) null else decode(text.substring(0, MARK_CHARS))
    return start != null &&
        start.size > Short.SIZE_BYTES &&
        ByteBuffer.wrap(start).getShort() == MARK
}

private fun readPart(text: String): HomeQrPart? {
    val code = decode(text) ?: return null
    val part = if (code.size > HEADER_BYTES) parsePart(code) else null
    code.fill(0)
    return part
}

/** Mark, count, index and length, and as many bytes as the length says. */
private fun parsePart(code: ByteArray): HomeQrPart? {
    val header = ByteBuffer.wrap(code).apply { position(Short.SIZE_BYTES) }
    val count = header.get().toUByte().toInt()
    val index = header.get().toUByte().toInt()
    val length = header.getInt()
    val valid =
        count in 1..MAX_PARTS &&
            index < count &&
            length <= MAX_PART_BYTES &&
            length == code.size - HEADER_BYTES
    return if (valid) HomeQrPart(count, index, code.copyOfRange(HEADER_BYTES, code.size)) else null
}

/**
 * A series holds the payload of a connection, or the text of a link, from which Amnezia leaves out
 * the scheme for its own service. The payload starts with its size, so its first byte is zero.
 */
private fun seriesText(link: ByteArray): String =
    when {
        link.first() == 0.toByte() -> {
            val encoded = Base64.getUrlEncoder().withoutPadding().encode(link)
            val text = SCHEME + String(encoded, Charsets.US_ASCII)
            encoded.fill(0)
            text
        }
        link.all { it.toInt().toChar().isBase64Url() } -> SCHEME + String(link, Charsets.US_ASCII)
        else -> String(link, Charsets.UTF_8)
    }

private fun Char.isBase64Url() =
    this in 'A'..'Z' || this in 'a'..'z' || this in '0'..'9' || this in "-_="

private fun decode(text: String): ByteArray? =
    try {
        Base64.getUrlDecoder().decode(text)
    } catch (_: IllegalArgumentException) {
        null
    }

private const val SCHEME = "vpn://"
private const val MARK: Short = 0x07C0
/** These characters hold the mark and the count. */
private const val MARK_CHARS = 4
private const val HEADER_BYTES = 8
private const val MAX_PART_BYTES = 850

/** Enough for a link of 64 KiB in a series of its text. As a payload it needs fewer parts. */
private const val MAX_PARTS = 78
/** The largest part and its header in Base64. */
private const val MAX_CODE_CHARS = (HEADER_BYTES + MAX_PART_BYTES + 2) / 3 * 4

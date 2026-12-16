package net.mullvad.mullvadvpn.feature.appicon.impl.decoy

import java.io.ByteArrayOutputStream
import java.io.File
import java.io.InputStream
import java.io.OutputStream
import java.nio.charset.CharacterCodingException
import java.nio.file.Files
import java.nio.file.NoSuchFileException

internal const val QUOTE_FILE = "decoy_quotes.txt"
private const val MAX_IMPORT_BYTES = 1024 * 1024

internal class QuoteStore(directory: File, private val initialContent: () -> String) {
    private val file = File(directory, QUOTE_FILE)

    @Synchronized
    fun read(): String =
        try {
            Files.readAllBytes(file.toPath()).decodeToString(throwOnInvalidSequence = true)
        } catch (_: NoSuchFileException) {
            initialContent().also(::save)
        }

    @Synchronized fun save(text: String) = writeDecoyFile(file, text)

    fun import(input: InputStream): Boolean {
        val text = readQuoteImport(input)?.takeIf { parseQuotes(it).isNotEmpty() } ?: return false
        save(text)
        return true
    }

    fun export(output: OutputStream) = output.write(read().encodeToByteArray())
}

private fun readQuoteImport(input: InputStream): String? {
    val output = ByteArrayOutputStream()
    val buffer = ByteArray(DEFAULT_BUFFER_SIZE)
    var count = input.read(buffer)
    while (count >= 0) {
        if (output.size() + count > MAX_IMPORT_BYTES) return null
        output.write(buffer, 0, count)
        count = input.read(buffer)
    }
    return try {
        output.toByteArray().decodeToString(throwOnInvalidSequence = true)
    } catch (_: CharacterCodingException) {
        null
    }
}

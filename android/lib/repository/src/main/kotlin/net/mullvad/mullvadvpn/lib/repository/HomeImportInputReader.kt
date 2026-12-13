package net.mullvad.mullvadvpn.lib.repository

import arrow.core.Either
import arrow.core.flatMap
import java.io.InputStream
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.runInterruptible
import net.mullvad.mullvadvpn.lib.model.HomeImportError
import net.mullvad.mullvadvpn.lib.model.HomeImportPreview
import net.mullvad.mullvadvpn.lib.model.HomeImportSource
import net.mullvad.mullvadvpn.lib.model.MAX_HOME_IMPORT_BYTES

internal class HomeImportInputReader(private val ioDispatcher: CoroutineDispatcher) {
    suspend fun fromPaste(paste: String, preview: PreviewConfiguration) =
        if (paste.length > MAX_HOME_IMPORT_BYTES) {
            Either.Left(HomeImportError.InputTooLarge)
        } else {
            Either.catch { paste.encodeToByteArray(throwOnInvalidSequence = true) }
                .mapLeft { HomeImportError.InvalidInput }
                .flatMap { it.previewAndClear(preview) }
        }

    suspend fun fromDocument(
        open: () -> InputStream?,
        preview: PreviewConfiguration,
    ): ImportResult {
        val buffer = ByteArray(MAX_HOME_IMPORT_BYTES + 1)
        return try {
            Either.catch {
                    runInterruptible(ioDispatcher) {
                        requireNotNull(open()).use { it.readInto(buffer) }
                    }
                }
                .mapLeft {
                    if (it is CancellationException) throw it
                    HomeImportError.DocumentUnreadable
                }
                .flatMap { count ->
                    currentCoroutineContext().ensureActive()
                    if (count > MAX_HOME_IMPORT_BYTES) {
                        Either.Left(HomeImportError.InputTooLarge)
                    } else {
                        buffer.copyOf(count).previewAndClear(preview)
                    }
                }
        } finally {
            buffer.fill(0)
        }
    }

    private suspend fun ByteArray.previewAndClear(preview: PreviewConfiguration): ImportResult =
        try {
            if (size > MAX_HOME_IMPORT_BYTES) {
                Either.Left(HomeImportError.InputTooLarge)
            } else {
                currentCoroutineContext().ensureActive()
                preview(HomeImportSource.Configuration(this))
            }
        } finally {
            fill(0)
        }

    private fun InputStream.readInto(buffer: ByteArray): Int {
        var size = 0
        while (size < buffer.size) {
            val count = readChunk(buffer, size)
            if (count < 0) break
            size += count
        }
        return size
    }

    private fun InputStream.readChunk(buffer: ByteArray, index: Int): Int {
        val count = read(buffer, index, buffer.size - index)
        if (count != 0) return count
        // A provider returning zero must not cause a spin.
        val byte = read()
        return if (byte < 0) {
            -1
        } else {
            buffer[index] = byte.toByte()
            1
        }
    }
}

private typealias ImportResult = Either<HomeImportError, HomeImportPreview>

private typealias PreviewConfiguration = suspend (HomeImportSource.Configuration) -> ImportResult

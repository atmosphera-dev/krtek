package net.mullvad.mullvadvpn.feature.home.impl.playground

import android.content.ContentResolver
import android.graphics.ImageDecoder
import android.net.Uri
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import java.io.IOException
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import net.mullvad.mullvadvpn.feature.home.impl.connect.MascotArtwork

class PlaygroundViewModel(private val ioDispatcher: CoroutineDispatcher) : ViewModel() {
    internal val simulation = PlaygroundSimulation(viewModelScope)
    private val mutableArtwork = MutableStateFlow(MascotArtwork<ImageBitmap>())
    internal val artwork = mutableArtwork.asStateFlow()
    private val mutableLoadError = MutableStateFlow<ArtworkSlot?>(null)
    internal val loadError = mutableLoadError.asStateFlow()
    private val pendingLoads = mutableMapOf<ArtworkSlot, Job>()

    internal fun loadArtwork(slot: ArtworkSlot, resolver: ContentResolver, uri: Uri) {
        pendingLoads.remove(slot)?.cancel()
        mutableLoadError.value = null
        pendingLoads[slot] = viewModelScope.launch {
            val image = withContext(ioDispatcher) { decodeArtwork(resolver, uri) }
            if (image != null) {
                mutableArtwork.update { it.replace(slot.drawable, image) }
            } else {
                mutableLoadError.value = slot
            }
        }
    }

    internal fun resetArtwork(slot: ArtworkSlot) {
        pendingLoads.remove(slot)?.cancel()
        mutableArtwork.update { it.reset(slot.drawable) }
        mutableLoadError.update { it.takeUnless { previous -> previous == slot } }
    }
}

internal const val PngMimeType = "image/png"
private const val MaxArtworkEdge = 2048

private fun decodeArtwork(resolver: ContentResolver, uri: Uri): ImageBitmap? =
    try {
        ImageDecoder.decodeBitmap(ImageDecoder.createSource(resolver, uri)) { decoder, info, _ ->
                if (info.mimeType != PngMimeType) throw IOException("Not a PNG")
                decoder.allocator = ImageDecoder.ALLOCATOR_SOFTWARE
                val (width, height) = artworkSize(info.size.width, info.size.height)
                decoder.setTargetSize(width, height)
            }
            .asImageBitmap()
    } catch (_: IOException) {
        null
    } catch (_: SecurityException) {
        null
    }

internal fun artworkSize(width: Int, height: Int): Pair<Int, Int> {
    val edge = maxOf(width, height)
    if (edge <= MaxArtworkEdge) return width to height
    fun scale(size: Int): Int = (size.toLong() * MaxArtworkEdge / edge).toInt().coerceAtLeast(1)
    return scale(width) to scale(height)
}

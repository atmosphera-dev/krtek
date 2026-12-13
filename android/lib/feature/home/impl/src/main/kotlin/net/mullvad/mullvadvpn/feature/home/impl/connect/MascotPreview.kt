package net.mullvad.mullvadvpn.feature.home.impl.connect

import androidx.annotation.DrawableRes
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.MotionDurationScale
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.painter.BitmapPainter
import kotlin.math.roundToInt

internal const val MinAnimationSpeed = 0.25f
internal const val MaxAnimationSpeed = 2f

internal data class MascotPreview(
    val showStars: Boolean,
    val reduceMotion: Boolean,
    val speed: Float,
    val artwork: MascotArtwork<ImageBitmap>,
)

internal data class MascotArtwork<T>(private val overrides: Map<Int, T> = emptyMap()) {
    fun resolve(@DrawableRes resource: Int): T? = overrides[resource]

    fun replace(@DrawableRes resource: Int, image: T): MascotArtwork<T> =
        MascotArtwork(overrides + (resource to image))

    fun reset(@DrawableRes resource: Int): MascotArtwork<T> = MascotArtwork(overrides - resource)
}

@Composable
internal fun MascotArtwork<ImageBitmap>.painter(@DrawableRes resource: Int): BitmapPainter? {
    val image = resolve(resource)
    return remember(image) { image?.let { BitmapPainter(it) } }
}

internal fun scaledMillis(millis: Float, speed: Float): Int =
    (millis / speed.coerceIn(MinAnimationSpeed, MaxAnimationSpeed)).roundToInt()

internal object PreviewMotionDurationScale : MotionDurationScale {
    override val scaleFactor: Float = 1f
}

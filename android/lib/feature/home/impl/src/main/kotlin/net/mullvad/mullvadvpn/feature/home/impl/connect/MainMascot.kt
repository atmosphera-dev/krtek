package net.mullvad.mullvadvpn.feature.home.impl.connect

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Modifier
import androidx.compose.ui.MotionDurationScale
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Paint
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.drawIntoCanvas
import androidx.compose.ui.graphics.painter.Painter
import androidx.compose.ui.graphics.withSaveLayer
import androidx.compose.ui.res.painterResource
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.isActive
import kotlinx.coroutines.withContext
import net.mullvad.mullvadvpn.lib.ui.resource.R

private const val RevealMillis = 1600
private const val FadeMillis = 400
private const val MaskFeather = 0.16f
private const val ShowPlaceholderOrbitingStars = false

internal enum class MascotPresentation {
    Sketch,
    Wipe,
    Colour,
}

internal data class MascotTarget(
    val presentation: MascotPresentation,
    val colouring: MainMascotColouring,
    val showStars: Boolean,
)

internal fun mascotTarget(
    mullvad: MainConnectionStatus,
    wireGuard: MainConnectionStatus,
    showPlaceholderOrbitingStars: Boolean = ShowPlaceholderOrbitingStars,
): MascotTarget {
    val connecting =
        mullvad == MainConnectionStatus.Connecting || wireGuard == MainConnectionStatus.Connecting
    val colouring = mascotColouring(mullvad, wireGuard)
    val presentation =
        when {
            colouring != MainMascotColouring.Sketch -> MascotPresentation.Colour
            connecting -> MascotPresentation.Wipe
            else -> MascotPresentation.Sketch
        }
    return MascotTarget(presentation, colouring, connecting && showPlaceholderOrbitingStars)
}

internal data class MascotMask(val transparentThrough: Float, val opaqueFrom: Float)

internal fun mascotRevealMask(progress: Float): MascotMask {
    val top = 1f - progress.coerceIn(0f, 1f) * (1f + MaskFeather)
    return MascotMask(top, top + MaskFeather)
}

@Composable
internal fun MainMascot(target: MascotTarget, preview: MascotPreview? = null) {
    val motion = remember { MascotMotion(target) }
    val reduceMotion = preview?.reduceMotion
    val speed = preview?.speed ?: 1f
    LaunchedEffect(target, reduceMotion, speed) {
        if (reduceMotion == null) {
            val durationScale = currentCoroutineContext()[MotionDurationScale]
            snapshotFlow { durationScale?.scaleFactor == 0f }
                .collectLatest { motion.moveTo(target, it, speed) }
        } else {
            withContext(PreviewMotionDurationScale) { motion.moveTo(target, reduceMotion, speed) }
        }
    }
    val bundledSketch = painterResource(R.drawable.main_mascot_sketch)
    val sketch = preview?.artwork?.painter(R.drawable.main_mascot_sketch) ?: bundledSketch
    val colour =
        preview?.artwork?.painter(motion.colourResource) ?: painterResource(motion.colourResource)
    val artwork = bundledSketch.intrinsicSize
    Box(Modifier.aspectRatio(artwork.width / artwork.height, matchHeightConstraintsFirst = true)) {
        Canvas(Modifier.matchParentSize()) {
            drawMascot(sketch, colour, motion.reveal.value, motion.opacity.value)
        }
        if (target.showStars && reduceMotion != true) {
            OrbitingStarsPlaceholder(Modifier.matchParentSize(), preview)
        }
    }
}

private class MascotMotion(initial: MascotTarget) {
    private var previous = initial.presentation
    var colourResource by mutableStateOf(initial.colourResource())
        private set

    val reveal = Animatable(if (previous == MascotPresentation.Colour) 1f else 0f)
    val opacity = Animatable(if (previous == MascotPresentation.Sketch) 0f else 1f)

    suspend fun moveTo(target: MascotTarget, reduceMotion: Boolean, speed: Float) {
        val from = previous
        previous = target.presentation
        if (reduceMotion) {
            colourResource = target.colourResource()
            reveal.snapTo(1f)
            opacity.snapTo(if (previous == MascotPresentation.Sketch) 0f else 1f)
            return
        }
        when (target.presentation) {
            MascotPresentation.Sketch ->
                opacity.animateTo(
                    0f,
                    tween(scaledMillis(FadeMillis.toFloat(), speed), easing = LinearEasing),
                )
            MascotPresentation.Wipe -> {
                if (from != MascotPresentation.Wipe) reveal.snapTo(0f)
                colourResource = target.colourResource()
                opacity.snapTo(1f)
                repeatWipe(speed)
            }
            MascotPresentation.Colour -> {
                if (from == MascotPresentation.Wipe) finishWipe(speed) else reveal.snapTo(1f)
                colourResource = target.colourResource()
                opacity.snapTo(1f)
            }
        }
    }

    private suspend fun repeatWipe(speed: Float) {
        while (currentCoroutineContext().isActive) {
            finishWipe(speed)
            // Keep even an immediately-completed pass frame-bound while motion settings change.
            withFrameNanos {}
            reveal.snapTo(0f)
        }
    }

    private suspend fun finishWipe(speed: Float) {
        val remaining = scaledMillis((1f - reveal.value) * RevealMillis, speed)
        if (remaining == 0) reveal.snapTo(1f)
        else reveal.animateTo(1f, tween(remaining, easing = LinearEasing))
    }

    private fun MascotTarget.colourResource(): Int =
        if (presentation == MascotPresentation.Colour) colouring.drawable
        else R.drawable.krtek_mascot
}

private fun DrawScope.drawMascot(
    sketch: Painter,
    colour: Painter,
    progress: Float,
    opacity: Float,
) {
    if (progress == 0f || opacity == 0f) {
        with(sketch) { draw(size) }
    } else if (progress == 1f && opacity == 1f) {
        with(colour) { draw(size) }
    } else if (size.height > 0f && size.width > 0f) {
        val edge = mascotRevealMask(progress)
        val mask =
            Brush.verticalGradient(
                colors = listOf(Color.Transparent, Color.Black.copy(alpha = opacity)),
                startY = edge.transparentThrough * size.height,
                endY = edge.opaqueFrom * size.height,
            )
        val bounds = Rect(Offset.Zero, size)
        drawIntoCanvas { canvas ->
            canvas.withSaveLayer(bounds, Paint()) {
                with(sketch) { draw(size) }
                drawRect(mask, blendMode = BlendMode.DstOut)
                // Add the complementary masked layers, so the feather doesn't leave a dark seam.
                canvas.withSaveLayer(bounds, Paint().apply { blendMode = BlendMode.Plus }) {
                    with(colour) { draw(size) }
                    drawRect(mask, blendMode = BlendMode.DstIn)
                }
            }
        }
    }
}

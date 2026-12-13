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
private const val MaskFeather = 0.16f

internal data class MascotMask(val transparentThrough: Float, val opaqueFrom: Float)

internal fun mascotRevealMask(progress: Float): MascotMask {
    val top = 1f - progress.coerceIn(0f, 1f) * (1f + MaskFeather)
    return MascotMask(top, top + MaskFeather)
}

@Composable
internal fun MainMascot(state: MascotState, preview: MascotPreview? = null) {
    val motion = remember { MascotMotion(state) }
    val reduceMotion = preview?.reduceMotion
    val speed = preview?.speed ?: 1f
    LaunchedEffect(state, reduceMotion, speed) {
        if (reduceMotion == null) {
            val durationScale = currentCoroutineContext()[MotionDurationScale]
            snapshotFlow { durationScale?.scaleFactor == 0f }
                .collectLatest { motion.moveTo(state, it, speed) }
        } else {
            withContext(PreviewMotionDurationScale) { motion.moveTo(state, reduceMotion, speed) }
        }
    }
    val artwork = painterResource(R.drawable.main_mascot_disconnected).intrinsicSize
    Box(Modifier.aspectRatio(artwork.width / artwork.height, matchHeightConstraintsFirst = true)) {
        val pass = motion.pass
        val from = if (reduceMotion == true) state.destination else pass.from
        val to = if (reduceMotion == true) state.destination else pass.to
        val toPainter = mascotPainter(to, preview)
        MascotWipe(
            if (from == to) toPainter else mascotPainter(from, preview),
            toPainter,
            Modifier.matchParentSize(),
        ) {
            if (from == to) 1f else pass.reveal.value
        }
        if (preview != null && showMascotStars(state, preview.showStars, preview.reduceMotion)) {
            OrbitingStarsPlaceholder(Modifier.matchParentSize(), preview)
        }
    }
}

@Composable
private fun mascotPainter(image: MascotImage, preview: MascotPreview?): Painter =
    preview?.artwork?.painter(image.drawable) ?: painterResource(image.drawable)

@Composable
private fun MascotWipe(from: Painter, to: Painter, modifier: Modifier, progress: () -> Float) {
    Canvas(modifier) { drawMascot(from, to, progress()) }
}

private class MascotMotion(initial: MascotState) {
    private var previous = initial
    var pass by mutableStateOf(MascotPass(initial.established, initial.established))
        private set

    suspend fun moveTo(state: MascotState, reduceMotion: Boolean, speed: Float) {
        val transition = transitionFor(previous, state)
        val looping = transition.mode == MascotWipeMode.Loop
        // Settling into the same destination leaves the in-flight pass and its progress intact.
        val keepPass =
            pass.to == transition.to && (!looping || (previous == state && pass.from != pass.to))
        previous = state
        if (reduceMotion) {
            pass = MascotPass(transition.to, transition.to)
        } else {
            if (!keepPass) pass = MascotPass(transition.from, transition.to)
            if (pass.from != pass.to) pass.play(looping, speed)
        }
    }
}

private class MascotPass(val from: MascotImage, val to: MascotImage) {
    val reveal = Animatable(0f)

    suspend fun play(looping: Boolean, speed: Float) {
        do {
            finishWipe(speed)
            if (!looping) return
            // Keep even an immediately-completed pass frame-bound while motion settings change.
            withFrameNanos {}
            reveal.snapTo(0f)
        } while (currentCoroutineContext().isActive)
    }

    private suspend fun finishWipe(speed: Float) {
        val remaining = scaledMillis((1f - reveal.value) * RevealMillis, speed)
        if (remaining == 0) reveal.snapTo(1f)
        else reveal.animateTo(1f, tween(remaining, easing = LinearEasing))
    }
}

private fun DrawScope.drawMascot(from: Painter, to: Painter, progress: Float) {
    if (progress == 0f) {
        with(from) { draw(size) }
    } else if (progress == 1f) {
        with(to) { draw(size) }
    } else if (size.height > 0f && size.width > 0f) {
        val edge = mascotRevealMask(progress)
        val mask =
            Brush.verticalGradient(
                colors = listOf(Color.Transparent, Color.Black),
                startY = edge.transparentThrough * size.height,
                endY = edge.opaqueFrom * size.height,
            )
        val bounds = Rect(Offset.Zero, size)
        drawIntoCanvas { canvas ->
            canvas.withSaveLayer(bounds, Paint()) {
                with(from) { draw(size) }
                drawRect(mask, blendMode = BlendMode.DstOut)
                // Add the complementary masked layers, so the feather doesn't leave a dark seam.
                canvas.withSaveLayer(bounds, Paint().apply { blendMode = BlendMode.Plus }) {
                    with(to) { draw(size) }
                    drawRect(mask, blendMode = BlendMode.DstIn)
                }
            }
        }
    }
}

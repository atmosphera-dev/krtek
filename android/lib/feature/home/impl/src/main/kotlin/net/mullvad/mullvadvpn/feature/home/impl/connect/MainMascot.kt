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
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.graphics.drawscope.drawIntoCanvas
import androidx.compose.ui.graphics.painter.Painter
import androidx.compose.ui.graphics.withSaveLayer
import androidx.compose.ui.res.painterResource
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.isActive
import kotlinx.coroutines.withContext
import net.mullvad.mullvadvpn.feature.home.impl.connect.MascotWipeDirection.BottomToTop
import net.mullvad.mullvadvpn.feature.home.impl.connect.MascotWipeDirection.TopToBottom
import net.mullvad.mullvadvpn.lib.ui.resource.R
import net.mullvad.mullvadvpn.lib.ui.theme.LocalAppMascotHelmet

private const val RevealMillis = 1600
private const val MaskFeather = 0.16f

internal data class MascotMask(val start: Float, val end: Float)

internal fun shouldApplyMascotHelmet(
    image: MascotImage,
    helmetRes: Int?,
    hasCustomOverride: Boolean,
): Boolean = helmetRes != null && image != MascotImage.Frozen && !hasCustomOverride

internal fun mascotRevealMask(
    progress: Float,
    direction: MascotWipeDirection,
    band: MascotWipeBand,
): MascotMask {
    val span = band.endY - band.startY
    val feather = MaskFeather * span
    val distance = progress.coerceIn(0f, 1f) * (span + feather)
    val start =
        when (direction) {
            BottomToTop -> band.endY - distance
            TopToBottom -> band.startY + distance - feather
        }
    return MascotMask(start, start + feather)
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
    val helmetRes = LocalAppMascotHelmet.current
    val helmetPainter = helmetRes?.let { painterResource(it) }
    Box(Modifier.aspectRatio(artwork.width / artwork.height, matchHeightConstraintsFirst = true)) {
        val pass = motion.pass
        val from = if (reduceMotion == true) state.destination else pass.spec.from
        val to = if (reduceMotion == true) state.destination else pass.spec.to
        val toLayer = mascotLayer(to, preview, helmetRes, helmetPainter)
        MascotWipe(
            if (from == to) toLayer else mascotLayer(from, preview, helmetRes, helmetPainter),
            toLayer,
            pass.spec.direction,
            pass.spec.band,
            Modifier.matchParentSize(),
        ) {
            if (from == to) 1f else pass.reveal.value
        }
        if (preview != null && showMascotStars(state, preview.showStars, preview.reduceMotion)) {
            OrbitingStarsPlaceholder(Modifier.matchParentSize(), preview)
        }
    }
}

private data class MascotLayer(val painter: Painter, val helmet: Painter?)

@Composable
private fun mascotLayer(
    image: MascotImage,
    preview: MascotPreview?,
    helmetRes: Int?,
    helmetPainter: Painter?,
): MascotLayer {
    val customPainter = preview?.artwork?.painter(image.drawable)
    return MascotLayer(
        customPainter ?: painterResource(image.drawable),
        helmetPainter.takeIf { shouldApplyMascotHelmet(image, helmetRes, customPainter != null) },
    )
}

@Composable
private fun MascotWipe(
    from: MascotLayer,
    to: MascotLayer,
    direction: MascotWipeDirection,
    band: MascotWipeBand,
    modifier: Modifier,
    progress: () -> Float,
) {
    Canvas(modifier) { drawMascot(from, to, progress(), direction, band) }
}

internal data class MascotPassSpec(
    val from: MascotImage,
    val to: MascotImage,
    val direction: MascotWipeDirection,
    val band: MascotWipeBand,
)

internal fun shouldKeepActivePass(
    active: MascotPassSpec,
    transition: MascotTransition,
    sameState: Boolean,
): Boolean {
    if (active.to != transition.to || active.direction != transition.direction) return false
    // Settling keeps the current reveal and band, including an in-flight full-height Frozen exit.
    return transition.mode == MascotWipeMode.Once ||
        (sameState && active.from != active.to && active.band == transition.band)
}

private class MascotMotion(initial: MascotState) {
    private var previous = initial
    var pass by
        mutableStateOf(
            MascotPass(
                MascotPassSpec(
                    initial.established,
                    initial.established,
                    BottomToTop,
                    wipeBand(initial.established, initial.established),
                )
            )
        )
        private set

    suspend fun moveTo(state: MascotState, reduceMotion: Boolean, speed: Float) {
        val transition = transitionFor(previous, state)
        val looping = transition.mode == MascotWipeMode.Loop
        val keepPass = shouldKeepActivePass(pass.spec, transition, previous == state)
        previous = state
        if (reduceMotion) {
            pass =
                MascotPass(
                    MascotPassSpec(
                        transition.to,
                        transition.to,
                        transition.direction,
                        transition.band,
                    )
                )
        } else {
            if (!keepPass) {
                pass =
                    MascotPass(
                        MascotPassSpec(
                            transition.from,
                            transition.to,
                            transition.direction,
                            transition.band,
                        )
                    )
            }
            if (pass.spec.from != pass.spec.to) pass.play(looping, speed)
        }
    }
}

private class MascotPass(val spec: MascotPassSpec) {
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

private fun DrawScope.drawMascotLayer(painter: Painter, helmet: Painter?) {
    with(painter) { draw(size) }
    if (helmet != null) with(helmet) { draw(size) }
}

private fun DrawScope.drawMascot(
    from: MascotLayer,
    to: MascotLayer,
    progress: Float,
    direction: MascotWipeDirection,
    band: MascotWipeBand,
) {
    if (progress == 0f) {
        drawMascotLayer(from.painter, from.helmet)
    } else if (progress == 1f) {
        drawMascotLayer(to.painter, to.helmet)
    } else if (size.height > 0f && size.width > 0f) {
        val edge = mascotRevealMask(progress, direction, band)
        val colors =
            when (direction) {
                BottomToTop -> listOf(Color.Transparent, Color.Black)
                TopToBottom -> listOf(Color.Black, Color.Transparent)
            }
        val mask =
            Brush.verticalGradient(
                colors = colors,
                startY = edge.start * size.height,
                endY = edge.end * size.height,
            )
        val bounds = Rect(Offset.Zero, size)
        drawIntoCanvas { canvas ->
            canvas.withSaveLayer(bounds, Paint()) {
                drawMascotLayer(from.painter, from.helmet)
                // Outside the band, keep the source even when the gradient extends past an edge.
                clipRect(top = band.startY * size.height, bottom = band.endY * size.height) {
                    drawRect(mask, blendMode = BlendMode.DstOut)
                    // Add the complementary layers so the feather doesn't leave a dark seam.
                    canvas.withSaveLayer(bounds, Paint().apply { blendMode = BlendMode.Plus }) {
                        drawMascotLayer(to.painter, to.helmet)
                        drawRect(mask, blendMode = BlendMode.DstIn)
                    }
                }
            }
        }
    }
}

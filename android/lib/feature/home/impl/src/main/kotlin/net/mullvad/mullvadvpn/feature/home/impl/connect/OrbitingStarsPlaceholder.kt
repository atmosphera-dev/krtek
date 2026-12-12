package net.mullvad.mullvadvpn.feature.home.impl.connect

import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.roundToInt
import kotlin.math.sin
import net.mullvad.mullvadvpn.lib.ui.resource.R

private const val OrbitMillis = 2400
private const val StarCount = 4
private const val OrbitHorizontalRadius = 0.22f
private const val OrbitVerticalRadius = 0.1f
private const val OrbitTilt = 0.045f

// Coordinates in the fitted placeholder artwork, not in the surrounding hero panel.
private val PlaceholderHatCentre = Offset(0.5f, 0.24f)

internal fun placeholderOrbitPoint(angle: Float): Offset =
    PlaceholderHatCentre +
        Offset(
            OrbitHorizontalRadius * cos(angle),
            OrbitVerticalRadius * sin(angle) - OrbitTilt * cos(angle),
        )

@Composable
internal fun OrbitingStarsPlaceholder(modifier: Modifier = Modifier) {
    val transition = rememberInfiniteTransition(label = "orbiting stars")
    val revolution by
        transition.animateFloat(
            initialValue = 0f,
            targetValue = 1f,
            animationSpec = infiniteRepeatable(tween(OrbitMillis, easing = LinearEasing)),
            label = "revolution",
        )
    Box(modifier) {
        repeat(StarCount) { index ->
            val angle = 2 * PI.toFloat() * (revolution + index.toFloat() / StarCount)
            val point = placeholderOrbitPoint(angle)
            Image(
                painterResource(R.drawable.main_orbit_star_placeholder),
                contentDescription = null,
                modifier =
                    Modifier.align(
                            Alignment { size, space, _ ->
                                IntOffset(
                                    (point.x * space.width - size.width / 2f).roundToInt(),
                                    (point.y * space.height - size.height / 2f).roundToInt(),
                                )
                            }
                        )
                        .size(if (index % 2 == 0) 18.dp else 13.dp),
            )
        }
    }
}

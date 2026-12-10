package net.mullvad.mullvadvpn.feature.home.impl.connect

import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.unit.dp
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.sin
import net.mullvad.mullvadvpn.lib.ui.resource.R

private const val OrbitMillis = 2400
private const val StarCount = 4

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
    Box(modifier.size(width = 190.dp, height = 74.dp), contentAlignment = Alignment.Center) {
        repeat(StarCount) { index ->
            val angle = 2 * PI * (revolution + index.toFloat() / StarCount)
            Image(
                painterResource(R.drawable.main_orbit_star_placeholder),
                contentDescription = null,
                modifier =
                    Modifier.offset(
                            x = (84 * cos(angle)).dp,
                            y = (16 * sin(angle) - 8 * cos(angle)).dp,
                        )
                        .size(if (index % 2 == 0) 18.dp else 13.dp),
            )
        }
    }
}

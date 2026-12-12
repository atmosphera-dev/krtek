package net.mullvad.mullvadvpn.lib.ui.theme

import androidx.compose.material3.Typography
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.sp
import net.mullvad.mullvadvpn.lib.ui.theme.typeface.Atkinson
import net.mullvad.mullvadvpn.lib.ui.theme.typeface.Fraunces

internal val LamplightTypography =
    with(Typography()) {
        copy(
            displayLarge = displayLarge.heading(),
            displayMedium = displayMedium.heading(),
            displaySmall = displaySmall.heading(),
            headlineLarge = headlineLarge.heading(),
            headlineMedium = headlineMedium.heading(),
            headlineSmall = headlineSmall.heading(),
            titleLarge = titleLarge.heading().copy(fontSize = 23.sp),
            titleMedium = titleMedium.body(FontWeight.SemiBold),
            titleSmall = titleSmall.heading().copy(fontSize = 17.sp),
            bodyLarge = bodyLarge.body(),
            bodyMedium = bodyMedium.body(),
            bodySmall = bodySmall.body(),
            labelLarge = labelLarge.body(),
            labelMedium = labelMedium.body(),
            labelSmall = labelSmall.body(),
        )
    }

private fun TextStyle.heading() =
    copy(fontFamily = Fraunces, fontWeight = FontWeight.SemiBold, letterSpacing = 0.sp)

private fun TextStyle.body(weight: FontWeight = FontWeight.Normal) =
    copy(fontFamily = Atkinson, fontWeight = weight, letterSpacing = 0.sp)

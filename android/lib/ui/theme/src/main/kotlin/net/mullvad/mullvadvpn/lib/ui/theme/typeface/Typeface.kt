package net.mullvad.mullvadvpn.lib.ui.theme.typeface

import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontVariation
import androidx.compose.ui.text.font.FontWeight
import net.mullvad.mullvadvpn.lib.ui.theme.R

internal val Atkinson =
    FontFamily(
        atkinsonFont(FontWeight.Normal),
        atkinsonFont(FontWeight.Medium),
        atkinsonFont(FontWeight.SemiBold),
        atkinsonFont(FontWeight.Bold),
    )

private fun atkinsonFont(weight: FontWeight) =
    Font(
        resId = R.font.atkinson_hyperlegible_next,
        weight = weight,
        variationSettings = FontVariation.Settings(FontVariation.weight(weight.weight)),
    )

internal val Fraunces =
    FontFamily(
        Font(
            resId = R.font.fraunces,
            weight = FontWeight.SemiBold,
            variationSettings =
                FontVariation.Settings(
                    FontVariation.weight(FontWeight.SemiBold.weight),
                    FontVariation.Setting("SOFT", 100f),
                    FontVariation.Setting("WONK", 1f),
                ),
        )
    )

package net.mullvad.mullvadvpn.lib.ui.theme.color

import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.Color

private val FlameRedColor = Color(0xFFF25C43)
private val TangerineOrangeColor = Color(0xFFFA822B)
private val FlamingoPinkColor = Color(0xFFFB6AB2)
private val GrapePurpleColor = Color(0xFFB97AD0)
private val SkyBlueColor = Color(0xFF4AB8FA)
private val GrassGreenColor = Color(0xFF6EC244)
private val BarkBrownColor = Color(0xFFC08A5E)
private val ObsidianBlackColor = Color(0xFF8C8885)
private val AshGrayColor = Color(0xFFA8A5A2)
private val CloudWhiteColor = Color(0xFFEDEBE8)

enum class AppAccent(val color: Color) {
    Default(PaletteTokens.HatYellow),
    FlameRed(FlameRedColor),
    TangerineOrange(TangerineOrangeColor),
    FlamingoPink(FlamingoPinkColor),
    GrapePurple(GrapePurpleColor),
    SkyBlue(SkyBlueColor),
    GrassGreen(GrassGreenColor),
    BarkBrown(BarkBrownColor),
    ObsidianBlack(ObsidianBlackColor),
    AshGray(AshGrayColor),
    CloudWhite(CloudWhiteColor),
}

internal val LocalAppAccent = staticCompositionLocalOf { AppAccent.Default.color }

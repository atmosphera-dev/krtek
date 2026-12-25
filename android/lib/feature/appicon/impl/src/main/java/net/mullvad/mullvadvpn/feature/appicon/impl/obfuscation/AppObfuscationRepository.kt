package net.mullvad.mullvadvpn.feature.appicon.impl.obfuscation

import android.content.ComponentName
import android.content.pm.PackageManager
import android.content.pm.PackageManager.COMPONENT_ENABLED_STATE_DEFAULT
import android.content.pm.PackageManager.COMPONENT_ENABLED_STATE_DISABLED
import android.content.pm.PackageManager.COMPONENT_ENABLED_STATE_DISABLED_UNTIL_USED
import android.content.pm.PackageManager.COMPONENT_ENABLED_STATE_DISABLED_USER
import android.content.pm.PackageManager.COMPONENT_ENABLED_STATE_ENABLED
import android.content.pm.PackageManager.DONT_KILL_APP
import android.os.Build
import androidx.annotation.ChecksSdkIntAtLeast
import androidx.annotation.DrawableRes
import androidx.annotation.StyleRes
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.first
import net.mullvad.mullvadvpn.lib.model.PackageName
import net.mullvad.mullvadvpn.lib.ui.resource.R
import net.mullvad.mullvadvpn.lib.ui.theme.color.AppAccent

class AppObfuscationRepository(
    private val packageManager: PackageManager,
    private val self: PackageName,
    private val sdkInt: Int = Build.VERSION.SDK_INT,
) {
    private val _currentAppObfuscation = MutableStateFlow(identityToKeep(enabledIdentities()))
    val currentAppObfuscation: StateFlow<AppObfuscation> = _currentAppObfuscation

    val availableObfuscations: StateFlow<List<AppObfuscation>> =
        MutableStateFlow(AppObfuscation.entries)

    fun setAppObfuscation(appObfuscation: AppObfuscation) {
        enableOnly(appObfuscation)
        _currentAppObfuscation.value = appObfuscation
    }

    /**
     * Leaves exactly one launcher icon when an interrupted switch left none or several. Without an
     * icon the user cannot open the app, so this has to run on every start of the process: an app
     * update, a reboot, the tile and always-on VPN start it without an icon.
     */
    fun repairLauncherIcon() {
        enableOnly(currentAppObfuscation.value)
    }

    private fun enableOnly(identity: AppObfuscation) {
        val changes = launcherIconChanges(enabledIdentities(), identity)
        if (changesIconsTogether()) {
            // The system refuses an empty list
            if (changes.isNotEmpty()) {
                packageManager.setComponentEnabledSettings(
                    changes.map {
                        PackageManager.ComponentEnabledSetting(
                            it.identity.toComponentName(),
                            it.enabledSetting(),
                            DONT_KILL_APP,
                        )
                    }
                )
            }
        } else {
            changes.forEach {
                packageManager.setComponentEnabledSetting(
                    it.identity.toComponentName(),
                    it.enabledSetting(),
                    DONT_KILL_APP,
                )
            }
        }
    }

    @ChecksSdkIntAtLeast(api = Build.VERSION_CODES.TIRAMISU)
    private fun changesIconsTogether(): Boolean = sdkInt >= Build.VERSION_CODES.TIRAMISU

    private fun enabledIdentities(): List<AppObfuscation> =
        AppObfuscation.entries.filter(::isEnabled)

    private fun isEnabled(identity: AppObfuscation): Boolean =
        when (packageManager.getComponentEnabledSetting(identity.toComponentName())) {
            COMPONENT_ENABLED_STATE_DEFAULT -> identity == AppObfuscation.DEFAULT
            COMPONENT_ENABLED_STATE_ENABLED -> true
            COMPONENT_ENABLED_STATE_DISABLED -> false
            COMPONENT_ENABLED_STATE_DISABLED_USER,
            COMPONENT_ENABLED_STATE_DISABLED_UNTIL_USED ->
                error("Enabled setting only applicable for application")
            else -> error("Unknown component enabled setting")
        }

    private fun LauncherIconChange.enabledSetting(): Int =
        if (enable) COMPONENT_ENABLED_STATE_ENABLED else COMPONENT_ENABLED_STATE_DISABLED

    private fun AppObfuscation.toComponentName() = ComponentName(self.value, className)
}

internal data class LauncherIconChange(val identity: AppObfuscation, val enable: Boolean)

/**
 * The changes that leave [chosen] as the only launcher icon. It is enabled before any other is
 * disabled, so at least one icon is left wherever the changes are interrupted.
 */
internal fun launcherIconChanges(
    enabled: Collection<AppObfuscation>,
    chosen: AppObfuscation,
): List<LauncherIconChange> =
    listOf(chosen).minus(enabled).map { LauncherIconChange(it, enable = true) } +
        enabled.minus(chosen).map { LauncherIconChange(it, enable = false) }

/**
 * Which identity is active when the [enabled] launcher icons are not exactly one. With several, the
 * strongest disguise wins, so that Krtek does not show up on a phone where it was hidden. With none
 * the earlier choice is unknown.
 */
internal fun identityToKeep(enabled: Collection<AppObfuscation>): AppObfuscation =
    enabled.maxByOrNull(AppObfuscation::tier) ?: AppObfuscation.DEFAULT

/**
 * The [className] values must match the `android:name` attribute of the corresponding
 * `<activity-alias>` in the manifest. These use the original package name
 * (`net.mullvad.mullvadvpn.feature.appearance.impl.obfuscation`) to preserve the user's icon
 * selection across app upgrades — changing them would reset everyone's chosen icon.
 *
 * An entry owns everything that shows an identity while the app starts: launcher icon, banner,
 * label and splash. The system reads these from the manifest before any app code runs, so the
 * alias, its target activity and [splashThemeId] must agree. AppIdentitySplashTest enforces it.
 */
enum class AppObfuscation(
    val className: String,
    val iconId: Int,
    val bannerId: Int,
    val labelId: Int,
    @StyleRes val splashThemeId: Int,
    val tier: AppObfuscationTier,
    val accessibilityLabelId: Int = labelId,
    val accent: AppAccent = AppAccent.Default,
    @DrawableRes val mascotHelmetRes: Int? = null,
) {
    DEFAULT(
        "$ACTIVITY_ALIAS_PACKAGE.MainActivityAltDefault",
        R.mipmap.ic_launcher,
        R.mipmap.ic_banner,
        R.string.app_name,
        R.style.Theme_App_Starting_Krtek,
        AppObfuscationTier.Default,
    ),
    HELMET_FLAME_RED(
        "$ACTIVITY_ALIAS_PACKAGE.MainActivityAltHelmetFlameRed",
        R.mipmap.ic_launcher_helmet_flame_red,
        R.mipmap.ic_banner_helmet_flame_red,
        R.string.app_name,
        R.style.Theme_App_Starting_HelmetFlameRed,
        AppObfuscationTier.HelmetColor,
        R.string.helmet_flame_red,
        AppAccent.FlameRed,
        R.drawable.main_mascot_helmet_flame_red,
    ),
    HELMET_TANGERINE_ORANGE(
        "$ACTIVITY_ALIAS_PACKAGE.MainActivityAltHelmetTangerineOrange",
        R.mipmap.ic_launcher_helmet_tangerine_orange,
        R.mipmap.ic_banner_helmet_tangerine_orange,
        R.string.app_name,
        R.style.Theme_App_Starting_HelmetTangerineOrange,
        AppObfuscationTier.HelmetColor,
        R.string.helmet_tangerine_orange,
        AppAccent.TangerineOrange,
        R.drawable.main_mascot_helmet_tangerine_orange,
    ),
    HELMET_FLAMINGO_PINK(
        "$ACTIVITY_ALIAS_PACKAGE.MainActivityAltHelmetFlamingoPink",
        R.mipmap.ic_launcher_helmet_flamingo_pink,
        R.mipmap.ic_banner_helmet_flamingo_pink,
        R.string.app_name,
        R.style.Theme_App_Starting_HelmetFlamingoPink,
        AppObfuscationTier.HelmetColor,
        R.string.helmet_flamingo_pink,
        AppAccent.FlamingoPink,
        R.drawable.main_mascot_helmet_flamingo_pink,
    ),
    HELMET_GRAPE_PURPLE(
        "$ACTIVITY_ALIAS_PACKAGE.MainActivityAltHelmetGrapePurple",
        R.mipmap.ic_launcher_helmet_grape_purple,
        R.mipmap.ic_banner_helmet_grape_purple,
        R.string.app_name,
        R.style.Theme_App_Starting_HelmetGrapePurple,
        AppObfuscationTier.HelmetColor,
        R.string.helmet_grape_purple,
        AppAccent.GrapePurple,
        R.drawable.main_mascot_helmet_grape_purple,
    ),
    HELMET_SKY_BLUE(
        "$ACTIVITY_ALIAS_PACKAGE.MainActivityAltHelmetSkyBlue",
        R.mipmap.ic_launcher_helmet_sky_blue,
        R.mipmap.ic_banner_helmet_sky_blue,
        R.string.app_name,
        R.style.Theme_App_Starting_HelmetSkyBlue,
        AppObfuscationTier.HelmetColor,
        R.string.helmet_sky_blue,
        AppAccent.SkyBlue,
        R.drawable.main_mascot_helmet_sky_blue,
    ),
    HELMET_GRASS_GREEN(
        "$ACTIVITY_ALIAS_PACKAGE.MainActivityAltHelmetGrassGreen",
        R.mipmap.ic_launcher_helmet_grass_green,
        R.mipmap.ic_banner_helmet_grass_green,
        R.string.app_name,
        R.style.Theme_App_Starting_HelmetGrassGreen,
        AppObfuscationTier.HelmetColor,
        R.string.helmet_grass_green,
        AppAccent.GrassGreen,
        R.drawable.main_mascot_helmet_grass_green,
    ),
    HELMET_BARK_BROWN(
        "$ACTIVITY_ALIAS_PACKAGE.MainActivityAltHelmetBarkBrown",
        R.mipmap.ic_launcher_helmet_bark_brown,
        R.mipmap.ic_banner_helmet_bark_brown,
        R.string.app_name,
        R.style.Theme_App_Starting_HelmetBarkBrown,
        AppObfuscationTier.HelmetColor,
        R.string.helmet_bark_brown,
        AppAccent.BarkBrown,
        R.drawable.main_mascot_helmet_bark_brown,
    ),
    HELMET_OBSIDIAN_BLACK(
        "$ACTIVITY_ALIAS_PACKAGE.MainActivityAltHelmetObsidianBlack",
        R.mipmap.ic_launcher_helmet_obsidian_black,
        R.mipmap.ic_banner_helmet_obsidian_black,
        R.string.app_name,
        R.style.Theme_App_Starting_HelmetObsidianBlack,
        AppObfuscationTier.HelmetColor,
        R.string.helmet_obsidian_black,
        AppAccent.ObsidianBlack,
        R.drawable.main_mascot_helmet_obsidian_black,
    ),
    HELMET_ASH_GRAY(
        "$ACTIVITY_ALIAS_PACKAGE.MainActivityAltHelmetAshGray",
        R.mipmap.ic_launcher_helmet_ash_gray,
        R.mipmap.ic_banner_helmet_ash_gray,
        R.string.app_name,
        R.style.Theme_App_Starting_HelmetAshGray,
        AppObfuscationTier.HelmetColor,
        R.string.helmet_ash_gray,
        AppAccent.AshGray,
        R.drawable.main_mascot_helmet_ash_gray,
    ),
    HELMET_CLOUD_WHITE(
        "$ACTIVITY_ALIAS_PACKAGE.MainActivityAltHelmetCloudWhite",
        R.mipmap.ic_launcher_helmet_cloud_white,
        R.mipmap.ic_banner_helmet_cloud_white,
        R.string.app_name,
        R.style.Theme_App_Starting_HelmetCloudWhite,
        AppObfuscationTier.HelmetColor,
        R.string.helmet_cloud_white,
        AppAccent.CloudWhite,
        R.drawable.main_mascot_helmet_cloud_white,
    ),
    GAME(
        "$ACTIVITY_ALIAS_PACKAGE.MainActivityAltGame",
        R.mipmap.ic_launcher_game,
        R.mipmap.ic_banner_game,
        R.string.app_name_game,
        R.style.Theme_App_Starting_Game,
        AppObfuscationTier.LightDisguise,
    ),
    NINJA(
        "$ACTIVITY_ALIAS_PACKAGE.MainActivityAltNinja",
        R.mipmap.ic_launcher_ninja,
        R.mipmap.ic_banner_ninja,
        R.string.app_name_ninja,
        R.style.Theme_App_Starting_Ninja,
        AppObfuscationTier.LightDisguise,
    ),
    MOLESKIN(
        "$ACTIVITY_ALIAS_PACKAGE.MainActivityAltMoleskin",
        R.mipmap.ic_launcher_moleskin,
        R.mipmap.ic_banner_moleskin,
        R.string.app_name_moleskin,
        R.style.Theme_App_Starting_Moleskin,
        AppObfuscationTier.LightDisguise,
    ),
    WEATHER(
        "$ACTIVITY_ALIAS_PACKAGE.MainActivityAltWeather",
        R.mipmap.ic_launcher_weather,
        R.mipmap.ic_banner_weather,
        R.string.app_name_weather,
        R.style.Theme_App_Starting_Weather,
        AppObfuscationTier.StrongestDisguise,
    ),
    NOTES(
        "$ACTIVITY_ALIAS_PACKAGE.MainActivityAltNotes",
        R.mipmap.ic_launcher_notes,
        R.mipmap.ic_banner_notes,
        R.string.app_name_notes,
        R.style.Theme_App_Starting_Notes,
        AppObfuscationTier.StrongestDisguise,
    ),
    BROWSER(
        "$ACTIVITY_ALIAS_PACKAGE.MainActivityAltBrowser",
        R.mipmap.ic_launcher_browser,
        R.mipmap.ic_banner_browser,
        R.string.app_name_quote_of_the_day,
        R.style.Theme_App_Starting_Quote,
        AppObfuscationTier.StrongestDisguise,
    ),
}

/** Ordered from no disguise to the strongest one. */
enum class AppObfuscationTier {
    Default,
    HelmetColor,
    LightDisguise,
    StrongestDisguise,
}

internal data class ObfuscationSections(
    val default: AppObfuscation,
    val helmetColors: List<AppObfuscation>,
    val lightDisguises: List<AppObfuscation>,
    val strongestDisguises: List<AppObfuscation>,
)

internal fun obfuscationSections(entries: List<AppObfuscation>): ObfuscationSections {
    val byTier = entries.groupBy(AppObfuscation::tier)
    return ObfuscationSections(
        default = byTier.getValue(AppObfuscationTier.Default).single(),
        helmetColors = byTier[AppObfuscationTier.HelmetColor].orEmpty(),
        lightDisguises = byTier[AppObfuscationTier.LightDisguise].orEmpty(),
        strongestDisguises = byTier[AppObfuscationTier.StrongestDisguise].orEmpty(),
    )
}

internal fun initialAdvancedExpanded(current: AppObfuscation?): Boolean =
    current != null && isDisguise(current)

/** Whether the identity pretends to be another app, so nothing may name Krtek or Mullvad. */
fun isDisguise(identity: AppObfuscation): Boolean =
    when (identity.tier) {
        AppObfuscationTier.LightDisguise,
        AppObfuscationTier.StrongestDisguise -> true
        AppObfuscationTier.Default,
        AppObfuscationTier.HelmetColor -> false
    }

/** Returns once the identity is no longer the one that was active when this was called. */
suspend fun StateFlow<AppObfuscation>.awaitIdentityChange() {
    val initial = value
    first { it != initial }
}

internal fun requiresFirstScreenWarning(target: AppObfuscation): Boolean =
    target.tier == AppObfuscationTier.StrongestDisguise

private const val ACTIVITY_ALIAS_PACKAGE =
    "net.mullvad.mullvadvpn.feature.appearance.impl.obfuscation"

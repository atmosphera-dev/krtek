package utilities

object BuildTypes {
    const val DEBUG = "debug"
    const val RELEASE = "release"
    const val LEAK_CANARY = "leakCanary"

    const val NON_MINIFIED = "nonMinified"

    const val BENCHMARK = "benchmark"
}

object SigningConfigs {
    const val RELEASE = "release"
}

object FlavorDimensions {
    const val BILLING = "billing"
    const val INFRASTRUCTURE = "infrastructure"
}

object Flavors {
    const val OSS = "oss"
    const val PLAY = "play"

    const val PROD = "prod"
    const val DEVMOLE = "devmole"
    const val STAGEMOLE = "stagemole"
}

data class Variant(val buildType: String?, val productFlavors: Map<String, String>) {
    constructor(
        buildType: String?,
        productFlavors: List<Pair<String, String>>,
    ) : this(buildType, productFlavors.toMap())
}

data class VariantFilter(
    val billingPredicate: (billing: String?) -> Boolean = { true },
    val infrastructurePredicate: (infrastructure: String?) -> Boolean = { true },
    val buildTypePredicate: (buildType: String?) -> Boolean = { true },
)

fun Variant.matches(filter: VariantFilter): Boolean =
    with(filter) {
        val flavors = productFlavors.toMap()
        buildTypePredicate(buildType) &&
            infrastructurePredicate(flavors[FlavorDimensions.INFRASTRUCTURE]) &&
            billingPredicate(flavors[FlavorDimensions.BILLING])
    }

fun Variant.matchesAny(vararg filters: VariantFilter): Boolean = filters.any { matches(it) }

fun fullReleaseTasks(appVersion: AppVersion) =
    buildList<String> {
        add("createOssProdReleaseDistApk")
        add("createPlayProdReleaseDistApk")
        add("createPlayProdReleaseDistBundle")
        if (appVersion.isAlpha || appVersion.isDev) {
            add("createPlayDevmoleReleaseDistApk")
            add("createPlayStagemoleReleaseDistApk")
            add("createPlayDevmoleReleaseDistBundle")
            add("createPlayStagemoleReleaseDistBundle")
        }
    }

fun krtekArtifactBasename(
    versionName: AppVersionName,
    billingFlavor: String? = Flavors.OSS,
    infrastructureFlavor: String? = Flavors.PROD,
    buildType: String? = BuildTypes.RELEASE,
): String = buildString {
    append("Krtek-$versionName")
    if (billingFlavor != null && billingFlavor != Flavors.OSS) {
        append(".$billingFlavor")
    }
    if (infrastructureFlavor != null && infrastructureFlavor != Flavors.PROD) {
        append(".$infrastructureFlavor")
    }
    if (buildType != BuildTypes.RELEASE) {
        append(".$buildType")
    }
}

fun fullReleaseArtifacts(versionName: AppVersionName) =
    buildList<String> {
        val oss = krtekArtifactBasename(versionName)
        val play = krtekArtifactBasename(versionName, Flavors.PLAY)
        add("$oss.apk")
        add("$play.apk")
        add("$play.aab")
        if (versionName.isAlpha || versionName.isDev) {
            val devmole = krtekArtifactBasename(versionName, Flavors.PLAY, Flavors.DEVMOLE)
            val stagemole = krtekArtifactBasename(versionName, Flavors.PLAY, Flavors.STAGEMOLE)
            add("$devmole.apk")
            add("$stagemole.apk")
            add("$devmole.aab")
            add("$stagemole.aab")
        }
    }

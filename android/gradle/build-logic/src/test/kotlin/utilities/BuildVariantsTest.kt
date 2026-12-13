package utilities

import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Test

class BuildVariantsTest {
    @Test
    fun `ensure production OSS release has no flavor or build suffix`() {
        assertEquals("Krtek-2026.1", krtekArtifactBasename(AppVersionName("2026.1")))
    }

    @Test
    fun `ensure variant names retain billing infrastructure and build suffixes in order`() {
        val billingFlavors = mapOf(Flavors.OSS to "", Flavors.PLAY to ".play")
        val infrastructures =
            mapOf(
                Flavors.PROD to "",
                Flavors.DEVMOLE to ".devmole",
                Flavors.STAGEMOLE to ".stagemole",
            )
        val buildTypes =
            mapOf(
                BuildTypes.RELEASE to "",
                BuildTypes.DEBUG to ".debug",
                BuildTypes.LEAK_CANARY to ".leakCanary",
                BuildTypes.NON_MINIFIED to ".nonMinified",
                BuildTypes.BENCHMARK to ".benchmark",
            )

        billingFlavors.forEach { (billing, billingSuffix) ->
            infrastructures.forEach { (infrastructure, infrastructureSuffix) ->
                buildTypes.forEach { (buildType, buildSuffix) ->
                    assertEquals(
                        "Krtek-2026.1-beta1$billingSuffix$infrastructureSuffix$buildSuffix",
                        krtekArtifactBasename(
                            AppVersionName("2026.1-beta1"),
                            billing,
                            infrastructure,
                            buildType,
                        ),
                    )
                }
            }
        }
    }

    @Test
    fun `ensure stable and beta releases contain only production APKs and Play bundle`() {
        listOf("2026.1", "2026.1-beta1").forEach { version ->
            assertEquals(
                listOf("Krtek-$version.apk", "Krtek-$version.play.apk", "Krtek-$version.play.aab"),
                fullReleaseArtifacts(AppVersionName(version)),
            )
        }
    }

    @Test
    fun `ensure alpha and development releases also contain both test infrastructures`() {
        listOf("2026.1-alpha1", "2026.1-dev-abcdef").forEach { version ->
            assertEquals(
                listOf(
                    "Krtek-$version.apk",
                    "Krtek-$version.play.apk",
                    "Krtek-$version.play.aab",
                    "Krtek-$version.play.devmole.apk",
                    "Krtek-$version.play.stagemole.apk",
                    "Krtek-$version.play.devmole.aab",
                    "Krtek-$version.play.stagemole.aab",
                ),
                fullReleaseArtifacts(AppVersionName(version)),
            )
        }
    }
}

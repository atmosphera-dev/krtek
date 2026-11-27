package net.mullvad.mullvadvpn.talpid

import android.Manifest
import android.content.pm.PackageManager
import android.graphics.Rect
import android.os.SystemClock
import android.view.accessibility.AccessibilityNodeInfo
import androidx.test.platform.app.InstrumentationRegistry
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.mapNotNull
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import net.mullvad.mullvadvpn.app.MullvadApplication
import net.mullvad.mullvadvpn.lib.repository.SettingsRepository
import org.junit.jupiter.api.Test
import org.koin.android.ext.android.getKoin

class HomeTunnelInstrumentedTest {
    private val harness = LocalNetworkDeliveryInstrumentedTest()
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val target = instrumentation.targetContext

    @Test
    fun matrixRow() {
        val token = challenge()
        val row = HomeMatrixInputsTest(InstrumentationRegistry.getArguments())
        val fixture = HomeMatrixFixtureTest(target.filesDir, token, harness::report)
        harness.withForegroundConsumer { consumer, repository, connection ->
            HomeMatrixPolicyTest(repository).use { policy ->
                val probes = HomeMatrixProbesTest(consumer, fixture, row)
                val mullvad = HomeMatrixMullvadTest(harness, repository, connection)
                HomeMatrixRowTest(row, policy, probes, repository, fixture, mullvad).exercise()
            }
        }
        fixture.control("row-finish")
        harness.report("home_matrix_passed", token)
    }

    @Test
    fun scanPermissionOnlyAfterScan() {
        val token = challenge()
        withResumedMainActivity {
            val repository =
                (target.applicationContext as MullvadApplication)
                    .getKoin()
                    .get<SettingsRepository>()
            val before = runBlocking {
                withTimeout(30_000) {
                    repository.settingsUpdates.mapNotNull { it?.localNetworkAccess }.first()
                }
            }
            check(before.homeTunnels.isEmpty()) { "Stage an empty Home profile before this test" }
            val ui = HomeImportUiTest(harness::shell)
            ui.open()
            ui.denyFirstScan()
            check(repository.settingsUpdates.value?.localNetworkAccess == before) {
                "Denying camera permission changed the saved policy"
            }
            harness.report("home_scan_permission_passed", token)
        }
    }

    @Test
    fun homeLockdownDriver() {
        val token = challenge()
        withResumedMainActivity {
            val lockdown = PartialLockdownSettingsTest(harness::shell)
            check(!lockdown.read()) { "Stage lockdown OFF before this test" }
            var failure: Throwable? = null
            try {
                lockdown.set(true)
                harness.report("home_lockdown_framework_on", token)
            } catch (error: Throwable) {
                failure = error
                throw error
            } finally {
                try {
                    lockdown.set(false)
                    check(!lockdown.read())
                    harness.report("home_lockdown_framework_restored", token)
                } catch (restore: Throwable) {
                    failure?.addSuppressed(restore) ?: throw restore
                }
            }
        }
    }

    private fun challenge(): String {
        val token = InstrumentationRegistry.getArguments().getString("token")
        require(token != null && TOKEN.matches(token)) {
            "A 128-bit lowercase hex token is required"
        }
        harness.report("home_token", token)
        return token
    }

    private companion object {
        val TOKEN = Regex("[0-9a-f]{32}")
    }
}

/** Bounded accessibility interactions with the real activity, not Espresso/Compose idling. */
private class HomeImportUiTest(private val shell: (String) -> String) {
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val target = instrumentation.targetContext

    fun open() {
        tap(appControl("top_bar_settings_button_test_tag"))
        tap(appControl("vpn_settings_cell_test_tag", scroll = true))
        tap(appControl("local_network_sharing_entry", scroll = true))
    }

    fun denyFirstScan() {
        check(!cameraGranted()) { "Stage camera permission ungranted before this test" }
        tap(appControl("home_tunnel_add", scroll = true))
        val scan =
            find("Scan QR code", setOf(target.packageName)) {
                it.text?.toString() == "Scan QR code"
            }
        // The import sheet must already be in the active app window before permission is requested.
        check(!cameraGranted())
        tap(scan)
        val deny =
            find("camera permission denial", PERMISSION_CONTROLLERS) {
                it.viewIdResourceName?.endsWith(":id/permission_deny_button") == true
            }
        tap(deny)
        appControl("home_tunnel_add")
        check(!cameraGranted()) { "Camera permission was granted after denial" }
    }

    private fun cameraGranted() =
        target.checkSelfPermission(Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED

    private fun appControl(tag: String, scroll: Boolean = false): AccessibilityNodeInfo =
        find(tag, setOf(target.packageName), scroll) { it.viewIdResourceName == tag }

    private fun find(
        label: String,
        owners: Set<String>,
        scroll: Boolean = false,
        predicate: (AccessibilityNodeInfo) -> Boolean,
    ): AccessibilityNodeInfo {
        val deadline = SystemClock.elapsedRealtime() + 15_000
        var nextScroll = 0L
        while (SystemClock.elapsedRealtime() < deadline) {
            val root = instrumentation.uiAutomation.rootInActiveWindow
            if (root != null && root.packageName?.toString() in owners) {
                val nodes = nodes(root)
                nodes
                    .firstOrNull { it.isVisibleToUser && it.isEnabled && predicate(it) }
                    ?.let {
                        return it
                    }
                if (scroll && SystemClock.elapsedRealtime() >= nextScroll) {
                    nodes
                        .firstOrNull { it.isScrollable }
                        ?.performAction(AccessibilityNodeInfo.ACTION_SCROLL_FORWARD)
                    nextScroll = SystemClock.elapsedRealtime() + 350
                }
            }
            SystemClock.sleep(50)
        }
        error("Expected control did not render: $label")
    }

    private fun nodes(root: AccessibilityNodeInfo): List<AccessibilityNodeInfo> = buildList {
        val pending = ArrayDeque<AccessibilityNodeInfo>()
        pending.add(root)
        while (pending.isNotEmpty() && size < 2048) {
            val node = pending.removeFirst()
            add(node)
            for (index in 0 until node.childCount) node.getChild(index)?.let(pending::add)
        }
    }

    private fun tap(node: AccessibilityNodeInfo) {
        check(node.refresh()) { "Control left the active window" }
        val bounds = Rect().also(node::getBoundsInScreen)
        check(!bounds.isEmpty) { "Control has no visible bounds" }
        shell("input tap ${bounds.centerX()} ${bounds.centerY()}")
    }

    private companion object {
        val PERMISSION_CONTROLLERS =
            setOf("com.android.permissioncontroller", "com.google.android.permissioncontroller")
    }
}

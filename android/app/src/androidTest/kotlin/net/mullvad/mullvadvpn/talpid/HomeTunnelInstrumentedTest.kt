package net.mullvad.mullvadvpn.talpid

import android.Manifest
import android.content.ClipData
import android.content.ClipboardManager
import android.content.pm.PackageManager
import android.graphics.Rect
import android.os.Bundle
import android.os.PersistableBundle
import android.os.SystemClock
import android.view.accessibility.AccessibilityNodeInfo
import androidx.core.view.accessibility.AccessibilityNodeInfoCompat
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
        withMatrixRow(token, HomeMatrixRowTest::exercise)
        harness.report("home_matrix_passed", token)
    }

    @Test
    fun matrixRoaming() {
        val token = challenge()
        withMatrixRow(token, HomeMatrixRowTest::roam)
        harness.report("home_roaming_passed", token)
    }

    private fun withMatrixRow(token: String, block: (HomeMatrixRowTest) -> Unit) {
        val row = HomeMatrixInputsTest(InstrumentationRegistry.getArguments())
        val fixture = HomeMatrixFixtureTest(target.filesDir, token, harness::report)
        harness.withForegroundConsumer { consumer, repository, connection ->
            HomeMatrixPolicyTest(repository).use { policy ->
                val probes =
                    HomeMatrixProbesTest(consumer, fixture, row, harness::activeVpnDnsServers)
                val mullvad = HomeMatrixMullvadTest(harness, repository, connection)
                harness.daemonUnaryClient().use { transport ->
                    val readiness =
                        HomeMatrixReadinessTest(harness::activeVpnForwardingPrefixes) {
                            transport.rpc.GetHomeTunnelStatus().execute(Unit)
                        }
                    block(
                        HomeMatrixRowTest(
                            row,
                            policy,
                            probes,
                            repository,
                            fixture,
                            mullvad,
                            readiness,
                        )
                    )
                }
            }
        }
        fixture.mark("row-finish")
    }

    @Test
    fun importAndSecrets() {
        val token = challenge()
        val resume = InstrumentationRegistry.getArguments().getString("home_import_resume")
        require(resume == null || (resume != token && TOKEN.matches(resume)))
        withImportScenario(token) { it.exercise(resume) }
        val marker = if (resume == null) "home_import_saved" else "home_import_passed"
        harness.report(marker, token)
    }

    @Test
    fun cameraQrIntake() {
        val token = challenge()
        withImportScenario(token, HomeImportScenarioTest::cameraQrIntake)
        harness.report("home_qr_camera_passed", token)
    }

    private fun withImportScenario(token: String, block: (HomeImportScenarioTest) -> Unit) {
        val fixture = HomeMatrixFixtureTest(target.filesDir, token, harness::report)
        withResumedMainActivity {
            val repository =
                (target.applicationContext as MullvadApplication)
                    .getKoin()
                    .get<SettingsRepository>()
            val ui = HomeImportUiTest(harness::shell)
            val audit = HomeImportAuditTest(target, token)
            block(HomeImportScenarioTest(ui, repository, fixture, audit))
        }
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
        val fixture = HomeMatrixFixtureTest(target.filesDir, token, harness::report)
        withResumedMainActivity {
            val lockdown = PartialLockdownSettingsTest(harness::shell)
            check(!lockdown.read()) { "Stage lockdown OFF before this test" }
            fixture.control("lockdown-arm-relay-witness")
            var failure: Throwable? = null
            try {
                lockdown.set(true)
                harness.report("home_lockdown_framework_on", token)
                // With always-on, enabling lockdown starts the upstream Mullvad tunnel.
                fixture.control("lockdown-witness-connected")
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
internal class HomeImportUiTest(private val shell: (String) -> String) {
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val target = instrumentation.targetContext

    fun open() {
        activate(appControl("top_bar_settings_button_test_tag"))
        activate(appControl("vpn_settings_cell_test_tag", scroll = true))
        activate(appControl("local_network_sharing_entry", scroll = true))
    }

    fun denyFirstScan() {
        // The import sheet must already be in the active app window before permission is requested.
        val scan = method("Scan QR code")
        check(!cameraGranted())
        activate(scan)
        activate(permissionButton("permission_deny_button"))
        appControl("home_tunnel_add", scroll = true)
        check(!cameraGranted()) { "Camera permission was granted after denial" }
    }

    fun scan(requestGrant: Boolean) {
        val scan = method("Scan QR code")
        check(cameraGranted() != requestGrant)
        activate(scan)
        if (requestGrant) activate(permissionButton("permission_allow_foreground_only_button"))
        appText("Point the camera at a WireGuard configuration QR code.")
        check(cameraGranted())
    }

    fun paste(config: String) {
        activate(method("Paste configuration"))
        val field = editorField("WireGuard configuration")
        tap(field)
        val clipboard = checkNotNull(target.getSystemService(ClipboardManager::class.java))
        val clip = ClipData.newPlainText("WireGuard configuration", config)
        clip.description.extras =
            PersistableBundle().apply {
                putBoolean("android.content.extra.IS_SENSITIVE", true)
            }
        clipboard.setPrimaryClip(clip)
        try {
            val paste = AccessibilityNodeInfo.AccessibilityAction.ACTION_PASTE
            val focused =
                find("focused import field", setOf(target.packageName)) {
                    it.isEditable && it.isFocused && paste in it.actionList
                }
            check(focused.performAction(paste.id)) { "Clipboard paste was not accepted" }
        } finally {
            clipboard.clearPrimaryClip()
        }
        reviewInput()
    }

    fun manual(fields: Map<String, String>) {
        activate(method("Enter manually"))
        for ((label, value) in fields) {
            val node = editorField(label)
            val input =
                Bundle().apply {
                    putCharSequence(
                        AccessibilityNodeInfo.ACTION_ARGUMENT_SET_TEXT_CHARSEQUENCE,
                        value,
                    )
                }
            check(node.performAction(AccessibilityNodeInfo.ACTION_SET_TEXT, input)) {
                "Manual text entry failed: $label"
            }
            if (label == "Private key" || label == "Preshared key (optional)") {
                val refreshed = checkNotNull(instrumentation.uiAutomation.rootInActiveWindow)
                check(nodes(refreshed).none { it.text?.contains(value) == true }) {
                    "Manual secret field lost its masking"
                }
            }
        }
        reviewInput()
    }

    fun document() {
        activate(method("Choose .conf file"))
        activate(
            find("staged WireGuard document", DOCUMENT_PICKERS, scroll = true) {
                it.text?.toString() == "krtek-import.conf"
            }
        )
    }

    fun preview(config: HomeImportConfigTest) {
        // Do not inspect the outgoing input screen: paste intentionally contains the source text.
        appText("Review home tunnel")
        appText(config.endpoint, audit = config::checkUiText)
        appText(config.address, audit = config::checkUiText)
        appText("Keys are hidden.", audit = config::checkUiText)
        appText(config.dns, audit = config::checkUiText)
        appControl("home_tunnel_route_${config.route}", scroll = true, audit = config::checkUiText)
        appText(
            "The home tunnel stays off until you turn it on.",
            scroll = true,
            audit = config::checkUiText,
        )
    }

    fun selectRoute(config: HomeImportConfigTest) {
        val route =
            appControl(
                "home_tunnel_route_${config.route}",
                scroll = true,
                audit = config::checkUiText,
            )
        check(route.isCheckable) { "Home route choice was not a checkbox" }
        if (
            AccessibilityNodeInfoCompat.wrap(route).checked !=
                AccessibilityNodeInfoCompat.CHECKED_STATE_TRUE
        ) {
            activate(route)
        }
    }

    fun cancel() {
        activate(appControl("home_tunnel_cancel"))
        appControl("home_tunnel_add", scroll = true)
    }

    fun save() = activate(appControl("home_tunnel_save"))

    fun enable() = activate(appControl("home_tunnel_enabled", scroll = true))

    fun status(config: HomeImportConfigTest, connected: Boolean) {
        find(
            "Home connection status",
            setOf(target.packageName),
            scroll = true,
            audit = config::checkUiText,
        ) {
            it.viewIdResourceName == "home_tunnel_status" &&
                if (connected) it.text?.startsWith("Connected. Last handshake ") == true
                else it.text?.toString() == "Off"
        }
    }

    private fun editorField(label: String): AccessibilityNodeInfo {
        val node = appText(label, scroll = true)
        return generateSequence(node) { it.parent }.firstOrNull { it.isEditable }
            ?: error("Editable control did not render: $label")
    }

    private fun reviewInput() {
        appText("Review configuration")
        save()
    }

    private fun method(label: String): AccessibilityNodeInfo {
        activate(appControl("home_tunnel_add", scroll = true))
        return appText(label)
    }

    private fun activate(node: AccessibilityNodeInfo) {
        check(node.refresh() && node.isVisibleToUser && node.isEnabled) {
            "Control is no longer visible and enabled: ${node.viewIdResourceName}"
        }
        val owner = node.packageName?.toString()
        val action = AccessibilityNodeInfo.AccessibilityAction.ACTION_CLICK
        val clickable =
            generateSequence(node) { it.parent }
                .takeWhile { it.windowId == node.windowId && it.packageName?.toString() == owner }
                .firstOrNull { it.isVisibleToUser && it.isEnabled && action in it.actionList }
        check(clickable?.performAction(action.id) == true) {
            "Control rejected its accessibility click: ${node.viewIdResourceName}"
        }
    }

    private fun permissionButton(resource: String) =
        find(resource, PERMISSION_CONTROLLERS) {
            it.viewIdResourceName?.endsWith(":id/$resource") == true
        }

    private fun cameraGranted() =
        target.checkSelfPermission(Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED

    private fun appControl(
        tag: String,
        scroll: Boolean = false,
        audit: (CharSequence?) -> Unit = {},
    ): AccessibilityNodeInfo =
        find(tag, setOf(target.packageName), scroll, audit) { it.viewIdResourceName == tag }

    private fun appText(
        text: String,
        scroll: Boolean = false,
        audit: (CharSequence?) -> Unit = {},
    ): AccessibilityNodeInfo =
        find("app text", setOf(target.packageName), scroll, audit) {
            it.text?.toString() == text || it.hintText?.toString() == text
        }

    private fun find(
        label: String,
        owners: Set<String>,
        scroll: Boolean = false,
        audit: (CharSequence?) -> Unit = {},
        predicate: (AccessibilityNodeInfo) -> Boolean,
    ): AccessibilityNodeInfo {
        val deadline = SystemClock.elapsedRealtime() + 15_000
        var nextScroll = 0L
        while (SystemClock.elapsedRealtime() < deadline) {
            val root = instrumentation.uiAutomation.rootInActiveWindow
            if (root != null && root.packageName?.toString() in owners) {
                val nodes = nodes(root)
                nodes.forEach {
                    audit(it.text)
                    audit(it.contentDescription)
                    audit(it.hintText)
                }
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
        val DOCUMENT_PICKERS = setOf("com.android.documentsui", "com.google.android.documentsui")
    }
}

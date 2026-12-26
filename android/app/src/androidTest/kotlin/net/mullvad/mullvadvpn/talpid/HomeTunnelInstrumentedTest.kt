package net.mullvad.mullvadvpn.talpid

import android.Manifest
import android.content.ClipData
import android.content.ClipboardManager
import android.content.pm.PackageManager
import android.graphics.Bitmap
import android.os.PersistableBundle
import android.os.SystemClock
import android.view.accessibility.AccessibilityNodeInfo
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsConfiguration
import androidx.compose.ui.semantics.SemanticsNode
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.ComposeTimeoutException
import androidx.compose.ui.test.ComposeUiTest
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.SemanticsNodeInteraction
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsEnabled
import androidx.compose.ui.test.assertIsOn
import androidx.compose.ui.test.hasAnyDescendant
import androidx.compose.ui.test.hasScrollToIndexAction
import androidx.compose.ui.test.hasSetTextAction
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.performSemanticsAction
import androidx.compose.ui.test.v2.runComposeUiTest
import androidx.compose.ui.test.v2.runEmptyComposeUiTest
import androidx.compose.ui.text.AnnotatedString
import androidx.test.platform.app.InstrumentationRegistry
import java.io.File
import kotlin.test.assertEquals
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.mapNotNull
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import net.mullvad.mullvadvpn.app.MullvadApplication
import net.mullvad.mullvadvpn.feature.home.impl.connect.ConnectScreen
import net.mullvad.mullvadvpn.feature.home.impl.connect.ConnectUiState
import net.mullvad.mullvadvpn.feature.home.impl.connect.MainWireGuardState
import net.mullvad.mullvadvpn.lib.model.HomePauseReason
import net.mullvad.mullvadvpn.lib.model.HomeTunnelState
import net.mullvad.mullvadvpn.lib.model.TunnelState
import net.mullvad.mullvadvpn.lib.repository.ConnectionProxy
import net.mullvad.mullvadvpn.lib.repository.SettingsRepository
import net.mullvad.mullvadvpn.lib.ui.resource.R as CommonR
import net.mullvad.mullvadvpn.lib.ui.tag.MAIN_STATUS_TEST_TAG
import net.mullvad.mullvadvpn.lib.ui.theme.AppTheme
import org.junit.jupiter.api.Test
import org.koin.android.ext.android.getKoin

class HomeTunnelInstrumentedTest {
    private val harness = LocalNetworkDeliveryInstrumentedTest()
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val target = instrumentation.targetContext
    private val application
        get() = target.applicationContext as MullvadApplication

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

    @Test
    fun nestedModeTraffic() {
        val token = challenge()
        withMatrixRow(token, HomeMatrixRowTest::verifyNestedMode)
        harness.report("home_nested_traffic_passed", token)
    }

    @Test
    fun automaticSplitDns() {
        val token = challenge()
        withMatrixRow(token, HomeMatrixRowTest::verifyAutomaticSplitDns)
        harness.report("home_automatic_split_dns_passed", token)
    }

    @Test
    fun conditionalPaused() {
        val token = challenge()
        withMatrixRow(token, HomeMatrixRowTest::verifyConditionalPause)
        harness.report("home_conditional_paused_passed", token)
    }

    @Test
    fun conditionalActive() {
        val token = challenge()
        withMatrixRow(token, HomeMatrixRowTest::verifyConditionalActive)
        harness.report("home_conditional_active_passed", token)
    }

    @Test
    fun nestedModeSettings() {
        val token = challenge()
        withHomeImportUi { ui ->
            val repository = application.getKoin().get<SettingsRepository>()
            val before = runBlocking {
                withTimeout(30_000) {
                    repository.settingsUpdates.mapNotNull { it?.localNetworkAccess }.first()
                }
            }
            val profile = before.homeTunnels.single()
            check(profile.enabled && !profile.routeThroughMullvad)
            ui.open()
            ui.routeThroughMullvad()
            val expected =
                before.copy(homeTunnels = listOf(profile.copy(routeThroughMullvad = true)))
            runBlocking {
                withTimeout(30_000) {
                    repository.settingsUpdates.first { it?.localNetworkAccess == expected }
                    repository.homeTunnelStatus.first {
                        it?.state == HomeTunnelState.WaitingForMullvad
                    }
                }
            }
            ui.assertWaitingForMullvad()
            captureNestedScreen(token, "run27-wg-route-through-mullvad")
        }
        harness.report("home_nested_settings_passed", token)
    }

    @OptIn(ExperimentalTestApi::class)
    @Test
    fun nestedModeMainScreen() {
        val token = challenge()
        lateinit var state: ConnectUiState
        withResumedMainActivity {
            state = mainWireGuardScreenState { it == HomeTunnelState.WaitingForMullvad }
        }
        // Logged-out navigation goes to Login. Exercise the real main screen
        // with the exact policy and status read from the disconnected daemon.
        check(state.wireGuard.policy?.homeTunnels?.single()?.routeThroughMullvad == true)
        withMainScreen(state) {
            onNode(hasTestTag("home_tunnel_enabled"), useUnmergedTree = true)
                .performScrollTo()
                .assertIsDisplayed()
                .assertIsOn()
            onNode(hasText(target.getString(CommonR.string.home_tunnel_waiting_for_mullvad)))
                .assertIsDisplayed()
            onNode(hasText(target.getString(CommonR.string.error_state))).assertDoesNotExist()
            onNode(hasText(target.getString(CommonR.string.main_wireguard_direct)))
                .assertDoesNotExist()
            onNode(hasText(target.getString(CommonR.string.main_wireguard_lockdown)))
                .assertDoesNotExist()
            captureNestedScreen(token, "run27-main-dead-flowers")
        }
        harness.report("home_nested_main_passed", token)
    }

    @OptIn(ExperimentalTestApi::class)
    @Test
    fun conditionalPausedMainScreen() {
        val token = challenge()
        lateinit var state: ConnectUiState
        withResumedMainActivity {
            state = mainWireGuardScreenState {
                (it as? HomeTunnelState.PausedByCondition)?.reason is HomePauseReason.MatchingCidr
            }
        }
        val reason =
            (state.wireGuard.carrier as HomeTunnelState.PausedByCondition).reason
                as HomePauseReason.MatchingCidr
        withMainScreen(state) {
            onNode(hasTestTag(MAIN_STATUS_TEST_TAG) and hasText("Paused")).assertIsDisplayed()
            onNode(hasTestTag("home_tunnel_enabled"), useUnmergedTree = true).assertIsOn()
            onNode(hasText(target.getString(CommonR.string.home_tunnel_paused_on, reason.cidr)))
                .assertIsDisplayed()
            onNode(hasText(target.getString(CommonR.string.error_state))).assertDoesNotExist()
            captureNestedScreen(token, "run38-main-wireguard-paused")
        }
        harness.report("home_conditional_main_passed", token)
    }

    @OptIn(ExperimentalTestApi::class)
    private fun withMainScreen(state: ConnectUiState, verify: ComposeUiTest.() -> Unit) =
        runComposeUiTest {
            setContent {
                AppTheme {
                    ConnectScreen(
                        state = state,
                        onDisconnectClick = {},
                        onReconnectClick = {},
                        onConnectClick = {},
                        onCancelClick = {},
                        onSwitchLocationClick = {},
                        onOpenAppListing = {},
                        onManageAccountClick = {},
                        onChangelogClick = {},
                        onDismissChangelogClick = {},
                        onSettingsClick = {},
                        onAccountClick = {},
                        onDismissNewDeviceClick = {},
                        onNavigateToFeature = {},
                        onClickShowWireguardPortSettings = {},
                        onClickDismissAndroid16UpgradeWarning = {},
                        onClickShowAndroid16UpgradeInfo = {},
                        onClickShowMultihopMigrationWizard = {},
                        onClickDismissMigrateMultihopWarning = {},
                    )
                }
            }
            verify()
        }

    private fun mainWireGuardScreenState(accept: (HomeTunnelState) -> Boolean): ConnectUiState =
        runBlocking {
            val repository = application.getKoin().get<SettingsRepository>()
            val connection = application.getKoin().get<ConnectionProxy>()
            withTimeout(30_000) {
                val policy =
                    repository.settingsUpdates.mapNotNull { it?.localNetworkAccess }.first()
                check(policy.homeTunnels.single().enabled)
                val carrier =
                    repository.homeTunnelStatus.mapNotNull { it }.first { accept(it.state) }
                val tunnel = connection.tunnelState.first { it is TunnelState.Disconnected }
                ConnectUiState.INITIAL.copy(
                    tunnelState = tunnel,
                    wireGuard =
                        MainWireGuardState(
                            policy,
                            carrier.state,
                            lockdown = false,
                            network = carrier.network,
                        ),
                )
            }
        }

    private fun captureNestedScreen(token: String, name: String) {
        val output = File(target.filesDir, "$name-$token.png")
        check(output.createNewFile()) { "Screenshot destination already exists" }
        val screenshot = checkNotNull(instrumentation.uiAutomation.takeScreenshot())
        try {
            output.outputStream().use {
                check(screenshot.compress(Bitmap.CompressFormat.PNG, 100, it))
            }
        } finally {
            screenshot.recycle()
        }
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
        withHomeImportUi { ui ->
            val repository = application.getKoin().get<SettingsRepository>()
            val audit = HomeImportAuditTest(target, token)
            block(HomeImportScenarioTest(ui, repository, fixture, audit))
        }
    }

    @OptIn(ExperimentalTestApi::class)
    private fun withHomeImportUi(block: (HomeImportUiTest) -> Unit) = runEmptyComposeUiTest {
        withResumedMainActivity {
            try {
                block(HomeImportUiTest(this))
            } catch (failure: ComposeTimeoutException) {
                // Compose failures can include the input tree. Do not retain it.
                throw AssertionError("Home import did not reach Compose idle")
            }
        }
    }

    @Test
    fun scanPermissionOnlyAfterScan() {
        val token = challenge()
        withHomeImportUi { ui ->
            val repository = application.getKoin().get<SettingsRepository>()
            val before = runBlocking {
                withTimeout(30_000) {
                    repository.settingsUpdates.mapNotNull { it?.localNetworkAccess }.first()
                }
            }
            check(before.homeTunnels.isEmpty()) { "Stage an empty Home profile before this test" }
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

/** Compose owns app interactions; UiAutomation is reserved for Android-owned windows. */
@OptIn(ExperimentalTestApi::class)
internal class HomeImportUiTest(private val compose: ComposeUiTest) {
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val target = instrumentation.targetContext

    fun open() {
        clickTag("top_bar_settings_button_test_tag")
        clickTag("wireguard_settings_entry", scroll = true)
    }

    fun denyFirstScan() {
        // The import sheet must already be in the active app window before permission is requested.
        openMethods()
        check(!cameraGranted())
        clickMethod("Scan QR code", opensSystemWindow = true)
        choosePermission("permission_deny_button")
        requireAppTag("home_tunnel_add", scroll = true)
        check(!cameraGranted()) { "Camera permission was granted after denial" }
    }

    fun scan(requestGrant: Boolean) {
        openMethods()
        check(cameraGranted() != requestGrant)
        clickMethod("Scan QR code", opensSystemWindow = requestGrant)
        if (requestGrant) choosePermission("permission_allow_foreground_only_button")
        requireAppText("Point the camera at a WireGuard or Amnezia QR code.")
        check(cameraGranted())
    }

    fun paste(config: String) {
        openMethods()
        clickMethod("Paste configuration or link")
        val field = editorField("Configuration or Amnezia link")
        appStep("focus paste field") { activateApp(field) }
        val clipboard = checkNotNull(target.getSystemService(ClipboardManager::class.java))
        val clip = ClipData.newPlainText("WireGuard configuration", config)
        clip.description.extras =
            PersistableBundle().apply {
                putBoolean("android.content.extra.IS_SENSITIVE", true)
            }
        clipboard.setPrimaryClip(clip)
        try {
            appStep("clipboard paste") {
                check(
                    field.fetchSemanticsNode().config.getOrNull(SemanticsProperties.Focused) == true
                ) {
                    "Paste field did not receive focus"
                }
                field.performSemanticsAction(SemanticsActions.PasteText) { action ->
                    check(action()) { "Clipboard paste was not accepted" }
                }
                completeAppAction()
            }
        } finally {
            clipboard.clearPrimaryClip()
        }
        reviewInput()
    }

    fun manual(fields: Map<String, String>) {
        openMethods()
        clickMethod("Enter manually")
        for ((label, value) in fields) {
            appStep("manual text entry: $label") {
                val field = editorField(label)
                field.performSemanticsAction(SemanticsActions.SetText) { action ->
                    check(action(AnnotatedString(value))) { "Manual text entry failed: $label" }
                }
                completeAppAction()
                if (label == "Private key" || label == "Preshared key (optional)") {
                    check(
                        field.fetchSemanticsNode().config.contains(SemanticsProperties.Password)
                    ) {
                        "Manual secret field lost its password semantics"
                    }
                    auditAppText { text ->
                        check(!text.contains(value)) { "Manual secret field lost its masking" }
                    }
                }
            }
        }
        reviewInput()
    }

    fun document() {
        openMethods()
        clickMethod("Choose .conf or .vpn file", opensSystemWindow = true)
        activateSystemControl(
            findSystemControl("staged WireGuard document", DOCUMENT_PICKERS, scroll = true) {
                it.text?.toString() == "krtek-import.conf"
            },
            DOCUMENT_PICKERS,
        )
    }

    fun preview(config: HomeImportConfigTest) {
        // Do not inspect the outgoing input screen: paste intentionally contains the source text.
        requireAppText("Review WireGuard tunnel")
        requireAppText(config.endpoint, audit = config::checkUiText)
        requireAppText(config.address, audit = config::checkUiText)
        requireAppText("Keys are hidden.", audit = config::checkUiText)
        requireAppText(config.dns, audit = config::checkUiText)
        requireAppTag(
            "home_tunnel_route_${config.route}",
            scroll = true,
            audit = config::checkUiText,
        )
        requireAppText(
            "The WireGuard tunnel stays off until you turn it on.",
            scroll = true,
            audit = config::checkUiText,
        )
    }

    fun selectRoute(config: HomeImportConfigTest) =
        appStep("WireGuard route entry") {
            val route =
                findApp(
                    hasTestTag("home_tunnel_range_input_0") and hasSetTextAction(),
                    scroll = true,
                    audit = config::checkUiText,
                )
            route.performSemanticsAction(SemanticsActions.SetText) { setText ->
                check(setText(AnnotatedString(config.route))) {
                    "WireGuard route edit was rejected"
                }
            }
        }

    fun cancel() {
        clickTag("home_tunnel_cancel")
        requireAppTag("home_tunnel_add", scroll = true)
    }

    fun save() = clickTag("home_tunnel_save")

    fun enable() = clickTag("home_tunnel_enabled", scroll = true)

    fun routeThroughMullvad() = clickTag("home_tunnel_route_through_mullvad", scroll = true)

    fun assertWaitingForMullvad() {
        appStep("WireGuard waiting for Mullvad") {
            findApp(hasTestTag("home_tunnel_route_through_mullvad"), scroll = true)
                .assertIsDisplayed()
                .assertIsOn()
            findApp(
                    hasTestTag("home_tunnel_status") and hasText("Waiting for Mullvad"),
                    scroll = true,
                )
                .assertIsDisplayed()
        }
    }

    fun status(config: HomeImportConfigTest, connected: Boolean) =
        appStep("Home connection status") {
            val statusText =
                SemanticsMatcher("expected Home status") { node ->
                    node.config.getOrNull(SemanticsProperties.Text).orEmpty().any {
                        if (connected) it.text.startsWith("Connected. Last handshake ")
                        else it.text == "Off"
                    }
                }
            findApp(
                hasTestTag("home_tunnel_status") and statusText,
                scroll = true,
                audit = config::checkUiText,
            )
            Unit
        }

    private fun editorField(label: String): SemanticsNodeInteraction =
        appStep("editable field: $label") {
            val text = hasText(label)
            findApp(hasSetTextAction() and (text or hasAnyDescendant(text)), scroll = true)
        }

    private fun reviewInput() {
        requireAppText("Review configuration")
        save()
    }

    private fun openMethods() = clickTag("home_tunnel_add", scroll = true)

    private fun clickMethod(label: String, opensSystemWindow: Boolean = false) =
        appStep(label) { activateApp(findApp(hasText(label)), settle = !opensSystemWindow) }

    private fun clickTag(tag: String, scroll: Boolean = false) =
        appStep(tag) { activateApp(findApp(hasTestTag(tag), scroll = scroll)) }

    private fun requireAppTag(
        tag: String,
        scroll: Boolean = false,
        audit: ((CharSequence) -> Unit)? = null,
    ) {
        appStep(tag) { findApp(hasTestTag(tag), scroll, audit) }
    }

    private fun requireAppText(
        text: String,
        scroll: Boolean = false,
        audit: ((CharSequence) -> Unit)? = null,
    ) {
        appStep("rendered Home text") { findApp(hasText(text), scroll, audit) }
    }

    private fun findApp(
        matcher: SemanticsMatcher,
        scroll: Boolean = false,
        audit: ((CharSequence) -> Unit)? = null,
    ): SemanticsNodeInteraction {
        val matches = compose.onAllNodes(matcher, useUnmergedTree = true)
        if (scroll && matches.fetchSemanticsNodes().isEmpty()) {
            val lists = compose.onAllNodes(hasScrollToIndexAction())
            if (lists.fetchSemanticsNodes().size == 1) lists[0].performScrollToNode(matcher)
        }
        compose.waitUntil(timeoutMillis = 15_000) {
            audit?.let(::auditAppText)
            matches.fetchSemanticsNodes().isNotEmpty()
        }
        check(matches.fetchSemanticsNodes().size == 1) { "Ambiguous Home control" }
        val node = compose.onNode(matcher, useUnmergedTree = true)
        if (
            scroll &&
                generateSequence(node.fetchSemanticsNode().parent) { it.parent }
                    .any {
                        it.config.contains(SemanticsActions.ScrollBy)
                    }
        ) {
            node.performScrollTo()
        }
        audit?.let(::auditAppText)
        return node.assertIsDisplayed().assertIsEnabled()
    }

    private fun activateApp(control: SemanticsNodeInteraction, settle: Boolean = true) {
        val owner =
            TaggedActionResolver.resolve(
                control.fetchSemanticsNode(),
                SemanticsNode::children,
                SemanticsNode::parent,
                { it.config.getOrNull(SemanticsActions.OnClick)?.action != null },
                { it.config.contains(SemanticsProperties.ToggleableState) },
                { "id=${it.id}" },
            )
        val node =
            compose.onNode(
                SemanticsMatcher("Home action owner") { it.id == owner.id },
                useUnmergedTree = true,
            )
        check(
            node.fetchSemanticsNode().config.getOrNull(SemanticsActions.OnClick)?.action != null
        ) {
            "Home action owner has no live OnClick"
        }
        // Android performClick injects a tap, so a moving modal can still miss the resolved owner.
        node.assertIsDisplayed().assertIsEnabled().performSemanticsAction(
            SemanticsActions.OnClick
        ) { click ->
            check(click()) { "Home action owner rejected OnClick" }
        }
        if (settle) completeAppAction()
    }

    private fun completeAppAction() =
        ExternalUiActionCompletion.settle(instrumentation::waitForIdleSync, compose::waitForIdle)

    private fun auditAppText(audit: (CharSequence) -> Unit) {
        val any = SemanticsMatcher("all Home semantics") { true }
        compose.onAllNodes(any, useUnmergedTree = true).fetchSemanticsNodes().forEach { node ->
            renderedHomeText(node.config).forEach(audit)
        }
    }

    private fun <T> appStep(label: String, block: () -> T): T =
        try {
            block()
        } catch (failure: AssertionError) {
            // A Compose assertion can dump raw input from the tree. Keep the step name only.
            throw AssertionError(
                "Home Compose step failed: $label (${failure.javaClass.simpleName})"
            )
        } catch (failure: ComposeTimeoutException) {
            throw AssertionError("Home Compose step timed out: $label")
        }

    private fun activateSystemControl(node: AccessibilityNodeInfo, packages: Set<String>) {
        check(node.refresh() && node.isVisibleToUser && node.isEnabled) {
            "Android control is no longer visible and enabled"
        }
        val owner = node.packageName?.toString()
        check(owner in packages) { "Android control changed package" }
        val action = AccessibilityNodeInfo.AccessibilityAction.ACTION_CLICK
        val clickable =
            generateSequence(node) { it.parent }
                .takeWhile { it.windowId == node.windowId && it.packageName?.toString() == owner }
                .firstOrNull { it.isVisibleToUser && it.isEnabled && action in it.actionList }
        check(clickable?.performAction(action.id) == true) {
            "Control rejected its accessibility click: ${node.viewIdResourceName}"
        }
    }

    private fun choosePermission(resource: String) {
        val node =
            findSystemControl(resource, PERMISSION_CONTROLLERS) {
                it.viewIdResourceName?.endsWith(":id/$resource") == true
            }
        activateSystemControl(node, PERMISSION_CONTROLLERS)
        val deadline = SystemClock.elapsedRealtime() + 15_000
        while (SystemClock.elapsedRealtime() < deadline) {
            if (
                instrumentation.uiAutomation.rootInActiveWindow?.packageName?.toString() ==
                    target.packageName
            )
                return
            SystemClock.sleep(50)
        }
        error("Android permission dialog did not return control to the app")
    }

    private fun cameraGranted() =
        target.checkSelfPermission(Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED

    private fun findSystemControl(
        label: String,
        owners: Set<String>,
        scroll: Boolean = false,
        predicate: (AccessibilityNodeInfo) -> Boolean,
    ): AccessibilityNodeInfo {
        var nextScroll = 0L
        var match: AccessibilityNodeInfo? = null
        try {
            // The document request launches from a LaunchedEffect in the next composition.
            // Drive Compose's clock while waiting for the real Android-owned window.
            compose.waitUntil(timeoutMillis = 15_000) {
                val root = instrumentation.uiAutomation.rootInActiveWindow
                if (root != null && root.packageName?.toString() in owners) {
                    val nodes = nodes(root)
                    match = nodes.firstOrNull {
                        it.isVisibleToUser && it.isEnabled && predicate(it)
                    }
                    if (match == null && scroll && SystemClock.elapsedRealtime() >= nextScroll) {
                        nodes
                            .firstOrNull { it.isScrollable }
                            ?.performAction(AccessibilityNodeInfo.ACTION_SCROLL_FORWARD)
                        nextScroll = SystemClock.elapsedRealtime() + 350
                    }
                }
                match != null
            }
        } catch (_: ComposeTimeoutException) {
            error("Expected control did not render: $label")
        }
        return checkNotNull(match)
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

    private companion object {
        val PERMISSION_CONTROLLERS =
            setOf("com.android.permissioncontroller", "com.google.android.permissioncontroller")
        val DOCUMENT_PICKERS = setOf("com.android.documentsui", "com.google.android.documentsui")
    }
}

/** EditableText is visually transformed; InputText is the raw backing value, not UI. */
private fun renderedHomeText(semantics: SemanticsConfiguration): List<CharSequence> = buildList {
    addAll(semantics.getOrNull(SemanticsProperties.Text).orEmpty())
    semantics.getOrNull(SemanticsProperties.EditableText)?.let(::add)
    addAll(semantics.getOrNull(SemanticsProperties.ContentDescription).orEmpty())
}

class HomeImportRenderedSemanticsTest {
    @Test
    fun auditsTransformedTextAndDescriptionsWithoutReadingTheRawEditorValue() {
        val semantics =
            SemanticsConfiguration().apply {
                this[SemanticsProperties.Text] = listOf(AnnotatedString("Private key"))
                this[SemanticsProperties.ContentDescription] = listOf("Field description")
                this[SemanticsProperties.EditableText] = AnnotatedString("***")
                this[SemanticsProperties.InputText] = AnnotatedString("raw test canary")
            }
        assertEquals(
            listOf("Private key", "***", "Field description"),
            renderedHomeText(semantics).map(CharSequence::toString),
        )
    }
}

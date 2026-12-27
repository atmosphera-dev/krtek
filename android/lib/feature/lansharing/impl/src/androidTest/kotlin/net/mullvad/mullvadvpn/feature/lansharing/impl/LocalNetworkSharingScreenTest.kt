package net.mullvad.mullvadvpn.feature.lansharing.impl

import android.Manifest
import android.os.Build
import androidx.activity.compose.LocalActivityResultRegistryOwner
import androidx.activity.result.ActivityResultRegistry
import androidx.activity.result.ActivityResultRegistryOwner
import androidx.activity.result.contract.ActivityResultContract
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsEnabled
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.assertIsOff
import androidx.compose.ui.test.assertIsOn
import androidx.compose.ui.test.assertTextContains
import androidx.compose.ui.test.assertTextEquals
import androidx.compose.ui.test.click
import androidx.compose.ui.test.getUnclippedBoundsInRoot
import androidx.compose.ui.test.hasAnyAncestor
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.isDialog
import androidx.compose.ui.test.isToggleable
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.unit.dp
import androidx.core.app.ActivityOptionsCompat
import androidx.test.platform.app.InstrumentationRegistry
import de.mannodermaus.junit5.compose.ComposeContext
import io.mockk.MockKAnnotations
import java.util.UUID
import kotlin.math.abs
import net.mullvad.mullvadvpn.lib.common.Lc
import net.mullvad.mullvadvpn.lib.common.toLc
import net.mullvad.mullvadvpn.lib.model.ConnectedWifi
import net.mullvad.mullvadvpn.lib.model.ForwardingAvailability
import net.mullvad.mullvadvpn.lib.model.HomeDnsResolver
import net.mullvad.mullvadvpn.lib.model.HomeImportDraft
import net.mullvad.mullvadvpn.lib.model.HomeImportError
import net.mullvad.mullvadvpn.lib.model.HomeImportPreview
import net.mullvad.mullvadvpn.lib.model.HomeTunnel
import net.mullvad.mullvadvpn.lib.model.HomeTunnelState
import net.mullvad.mullvadvpn.lib.model.HomeTunnelStatus
import net.mullvad.mullvadvpn.lib.model.LocalBypassRule
import net.mullvad.mullvadvpn.lib.model.LocalCidr
import net.mullvad.mullvadvpn.lib.model.LocalNetworkAccess
import net.mullvad.mullvadvpn.lib.model.LocalNetworkStatus
import net.mullvad.mullvadvpn.lib.model.LocalRuleState
import net.mullvad.mullvadvpn.lib.model.LocalRuleStatus
import net.mullvad.mullvadvpn.lib.model.SplitDnsPathMode
import net.mullvad.mullvadvpn.lib.model.SplitDnsPolicy
import net.mullvad.mullvadvpn.lib.model.WifiUnknownReason
import net.mullvad.mullvadvpn.lib.ui.tag.CIRCULAR_PROGRESS_INDICATOR_TEST_TAG
import net.mullvad.mullvadvpn.screen.test.createEdgeToEdgeComposeExtension
import net.mullvad.mullvadvpn.screen.test.renderedTextColor
import net.mullvad.mullvadvpn.screen.test.setContentWithTheme
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertTrue
import org.junit.jupiter.api.BeforeEach
import org.junit.jupiter.api.Test
import org.junit.jupiter.api.extension.RegisterExtension

@OptIn(ExperimentalTestApi::class)
class LocalNetworkSharingScreenTest {
    @JvmField @RegisterExtension val composeExtension = createEdgeToEdgeComposeExtension()

    @BeforeEach
    fun setup() {
        MockKAnnotations.init(this)
    }

    private fun copy(id: Int) =
        InstrumentationRegistry.getInstrumentation().targetContext.getString(id)

    private fun createDefaultUiState(
        isModal: Boolean = false,
        isLanSharingEnabled: Boolean = false,
    ) = LocalNetworkSharingUiState(isModal = isModal, lanSharingEnabled = isLanSharingEnabled)

    private fun ComposeContext.initScreen(
        state: Lc<Boolean, LocalNetworkSharingUiState> = createDefaultUiState().toLc(),
        onLocalNetworkSharingEnable: (Boolean) -> Unit = {},
        onBackClick: () -> Unit = {},
        policyActions: LocalPolicyActions = LocalPolicyActions(),
        sdkInt: Int = Build.VERSION.SDK_INT,
        page: PolicySettingsPage = PolicySettingsPage.Local,
    ) {
        setContentWithTheme {
            LocalNetworkSharingScreen(
                state = state,
                onBackClick = onBackClick,
                onLocalNetworkSharingEnable = onLocalNetworkSharingEnable,
                policyActions = policyActions,
                sdkInt = sdkInt,
                page = page,
            )
        }
    }

    @Test
    fun testDefaultState() = composeExtension.use {
        // Arrange
        initScreen()

        // Assert
        onNodeWithText("Local network sharing").assertExists()
        onNodeWithTag("home_tunnel_add").assertDoesNotExist()
        onNodeWithTag("split_dns_enabled").assertDoesNotExist()
    }

    @Test
    fun unreadableWireGuardFileOffersToTryAgain() = composeExtension.use {
        val editor =
            HomeTunnelEditor.Import(
                requestId = UUID.randomUUID(),
                mode = HomeImportMode.Document,
                failure = HomeImportError.DocumentUnreadable,
            )
        initScreen(
            state = createDefaultUiState().copy(homeEditor = editor).toLc(),
            page = PolicySettingsPage.WireGuard,
        )
        onNodeWithText(copy(R.string.home_tunnel_document_unreadable)).assertExists()
        onNodeWithTag("home_tunnel_save").assertTextEquals("Try again").assertIsEnabled()
        onNodeWithText("Allow access").assertDoesNotExist()
    }

    @Test
    fun homeReviewDisablesDefaultRoutesButLetsTheUserChangeSelectedRanges() = composeExtension.use {
        val prefix = "192.168.50.0/24"
        val routes = listOf(prefix)
        val editor =
            HomeTunnelEditor.Import(
                requestId = UUID.randomUUID(),
                mode = HomeImportMode.Paste,
                preview =
                    HomeImportPreview(
                        draft = HomeImportDraft("fixture"),
                        routedPrefixes = routes,
                        peer =
                            HomeImportPreview.Peer(
                                listOf("0.0.0.0/0", "::/0", prefix),
                                "router.example.net",
                                51820,
                                null,
                            ),
                        network =
                            HomeImportPreview.Network(
                                listOf("10.14.0.2/32"),
                                null,
                                emptyList(),
                                emptyList(),
                            ),
                        amneziaWg = true,
                        ignored =
                            listOf(HomeImportPreview.IgnoredDirective("Interface", "PostUp", 1)),
                    ),
                routedPrefixes = routes,
            )
        val actions = mutableListOf<HomeTunnelAction>()
        initScreen(
            state = createDefaultUiState().copy(homeEditor = editor).toLc(),
            policyActions = LocalPolicyActions(home = { actions.add(it) }),
            page = PolicySettingsPage.WireGuard,
        )
        listOf("0.0.0.0/0", "::/0").forEach { defaultRoute ->
            val tag = "home_tunnel_route_$defaultRoute"
            onNodeWithTag(tag).assertIsNotEnabled()
            onNode(hasTestTag(tag) and hasClickAction()).assertDoesNotExist()
        }
        onNodeWithTag("home_tunnel_range_input_0").performScrollTo().assertTextContains(prefix)
        val removeRange =
            InstrumentationRegistry.getInstrumentation()
                .targetContext
                .getString(R.string.home_tunnel_range_remove, 1)
        onNodeWithContentDescription(removeRange).performScrollTo().performClick()
        onNodeWithTag("home_tunnel_save").performClick()
        assertEquals(
            listOf(
                HomeTunnelAction.UpdateRoutes(emptyList()),
                HomeTunnelAction.ConfirmImport(editor.requestId),
            ),
            actions,
        )
    }

    @Test
    fun homeImportSheetDispatchesTheChosenMethod() = composeExtension.use {
        val actions = mutableListOf<HomeTunnelAction>()
        initScreen(
            policyActions = LocalPolicyActions(home = { actions.add(it) }),
            page = PolicySettingsPage.WireGuard,
        )
        onNodeWithTag("home_tunnel_delete").assertDoesNotExist()
        onNodeWithTag("home_tunnel_add").performScrollTo().performClick()
        onNodeWithText(copy(R.string.home_tunnel_paste)).performClick()
        assertEquals(listOf(HomeTunnelAction.BeginImport(HomeImportMode.Paste)), actions)
    }

    @Test
    fun homeQrRequestsPermissionOnlyOnScanAndCancelsOnlyTheGrantedImport() = composeExtension.use {
        val registry = CameraPermissionRegistry()
        val actions = mutableListOf<HomeTunnelAction>()
        val request = UUID.randomUUID()
        val state = mutableStateOf(createDefaultUiState())
        setContentWithTheme {
            CompositionLocalProvider(LocalActivityResultRegistryOwner provides registry) {
                LocalNetworkSharingScreen(
                    state = state.value.toLc(),
                    onBackClick = {},
                    onLocalNetworkSharingEnable = {},
                    page = PolicySettingsPage.WireGuard,
                    policyActions =
                        LocalPolicyActions(
                            home = { action ->
                                actions.add(action)
                                when (action) {
                                    HomeTunnelAction.BeginImport(HomeImportMode.Scan) -> {
                                        // Show the scan pane without accessing real camera
                                        // hardware.
                                        state.value =
                                            createDefaultUiState()
                                                .copy(
                                                    homeEditor =
                                                        HomeTunnelEditor.Import(
                                                            requestId = request,
                                                            mode = HomeImportMode.Scan,
                                                            previewLoading = true,
                                                        )
                                                )
                                    }
                                    HomeTunnelAction.CancelImport(request) -> {
                                        state.value = createDefaultUiState()
                                    }
                                    else -> Unit
                                }
                            }
                        ),
                )
            }
        }
        val add = onNodeWithTag("home_tunnel_add")
        val scan = onNodeWithText(copy(R.string.home_tunnel_scan))
        val cancel = onNodeWithTag("home_tunnel_cancel")
        runOnIdle { assertTrue(registry.requests.isEmpty()) }
        add.performScrollTo().performClick()
        scan.assertIsDisplayed()
        runOnIdle { assertTrue(registry.requests.isEmpty()) }
        scan.performClick()
        runOnIdle {
            assertEquals(listOf(Manifest.permission.CAMERA), registry.requests)
            assertTrue(actions.isEmpty())
            registry.answer(false)
        }
        cancel.assertDoesNotExist()
        add.performScrollTo().performClick()
        scan.performClick()
        runOnIdle {
            assertEquals(List(2) { Manifest.permission.CAMERA }, registry.requests)
            assertTrue(actions.isEmpty())
            registry.answer(true)
        }
        cancel.assertIsDisplayed().performClick()
        cancel.assertDoesNotExist()
        runOnIdle {
            assertEquals(
                listOf(
                    HomeTunnelAction.BeginImport(HomeImportMode.Scan),
                    HomeTunnelAction.CancelImport(request),
                ),
                actions,
            )
        }
    }

    @Test
    fun unusableHomeAsksForAnotherImportAndCannotBeTurnedOn() = composeExtension.use {
        val profile =
            HomeTunnel(
                id = UUID.randomUUID(),
                enabled = true,
                routedPrefixes = listOf("10.14.0.0/24"),
                peer = HomeTunnel.Peer(emptyList(), "home.example", 51820, emptyList(), null),
                network = HomeTunnel.Network(emptyList(), null, emptyList()),
                secretRef = UUID.randomUUID(),
            )
        val unusable = HomeTunnelState.CredentialsUnavailable
        fun shown(on: Boolean, state: HomeTunnelState) =
            createDefaultUiState()
                .copy(
                    policy = LocalNetworkAccess(homeTunnels = listOf(profile.copy(enabled = on))),
                    homeTunnelStatus = HomeTunnelStatus(1u, state),
                )
                .toLc<Boolean, LocalNetworkSharingUiState>()
        val state = mutableStateOf(shown(on = true, unusable))
        setContentWithTheme {
            LocalNetworkSharingScreen(
                state = state.value,
                onBackClick = {},
                onLocalNetworkSharingEnable = {},
                page = PolicySettingsPage.WireGuard,
            )
        }
        val importAgain = copy(R.string.home_tunnel_keys_missing)
        val switch = onNodeWithTag("home_tunnel_enabled")
        val status = onNodeWithTag("home_tunnel_status", useUnmergedTree = true)
        for ((on, carrier, text) in
            listOf(
                Triple(true, unusable, importAgain),
                Triple(false, unusable, importAgain),
                Triple(true, HomeTunnelState.Connecting, copy(R.string.home_tunnel_connecting)),
                Triple(false, HomeTunnelState.Inactive, copy(R.string.home_tunnel_off)),
            )) {
            state.value = shown(on, carrier)
            waitForIdle()
            status.assertTextEquals(text)
            if (!on && carrier == unusable) switch.assertIsNotEnabled()
            else switch.assertIsEnabled()
        }
    }

    @Test
    fun configuredHomeDeletesOnlyAfterConfirmation() = composeExtension.use {
        val ranges = listOf("10.14.0.0/24")
        val profile =
            HomeTunnel(
                id = UUID.randomUUID(),
                enabled = false,
                routedPrefixes = ranges,
                peer =
                    HomeTunnel.Peer(
                        ranges,
                        "router.example.net",
                        51820,
                        List(32) { 1.toByte() },
                        null,
                    ),
                network = HomeTunnel.Network(listOf("10.14.0.2/24"), null, emptyList()),
                secretRef = UUID.randomUUID(),
            )
        val policy = LocalNetworkAccess(homeTunnels = listOf(profile))
        val actions = mutableListOf<HomeTunnelAction>()
        initScreen(
            state = createDefaultUiState().copy(policy = policy).toLc(),
            policyActions = LocalPolicyActions(home = { actions.add(it) }),
            page = PolicySettingsPage.WireGuard,
        )
        val delete = onNodeWithTag("home_tunnel_delete")
        delete.performScrollTo().performClick()
        onNodeWithText(copy(R.string.home_tunnel_delete_title)).assertIsDisplayed()
        assertTrue(actions.isEmpty())
        onNodeWithTag("local_access_dialog_cancel").performClick()
        onNodeWithText(copy(R.string.home_tunnel_delete_title)).assertDoesNotExist()
        assertTrue(actions.isEmpty())
        delete.performClick()
        onNodeWithTag("local_access_dialog_confirm").performClick()
        assertEquals(listOf(HomeTunnelAction.Delete(policy)), actions)
    }

    @Test
    fun failedDeleteErrorIsVisibleInsideTheRetainedDialog() = composeExtension.use {
        val state =
            mutableStateOf(
                createDefaultUiState()
                    .copy(
                        policy = LocalNetworkAccess(rules = listOf(homeRule)),
                        deleteTarget = LocalRuleDeleteTarget(LocalRuleDraft.from(homeRule)),
                    )
            )
        setContentWithTheme {
            LocalNetworkSharingScreen(
                state = state.value.toLc(),
                onBackClick = {},
                onLocalNetworkSharingEnable = {},
                policyActions =
                    LocalPolicyActions(
                        onDelete = {
                            state.value = state.value.copy(error = R.string.local_access_conflict)
                        },
                        onCancelDelete = {
                            state.value = state.value.copy(error = null, deleteTarget = null)
                        },
                    ),
            )
        }
        val error =
            onNode(hasText(copy(R.string.local_access_conflict)) and hasAnyAncestor(isDialog()))
        error.assertDoesNotExist()
        onNodeWithTag("local_access_dialog_confirm").performClick()
        error.assertExists("Delete error missing from the dialog").assertIsDisplayed()
        onNodeWithTag("local_access_dialog_cancel").performClick()
        error.assertDoesNotExist()
    }

    @Test
    fun givenLoadingStateShouldShowLoadingSpinner() = composeExtension.use {
        // Arrange
        initScreen(state = Lc.Loading(true))

        // Assert
        onNodeWithTag(CIRCULAR_PROGRESS_INDICATOR_TEST_TAG).assertExists()
    }

    @Test
    fun excludedAppsSwitchSavesImmediatelyBelowMasterWithoutConfirmation() = composeExtension.use {
        val saved = mutableListOf<Boolean>()
        initScreen(
            policyActions = LocalPolicyActions(onExcludedAppsSkipLocalRules = { saved.add(it) })
        )
        val label = "Excluded apps skip local rules"
        onNodeWithTag("local_excluded_apps_skip").performScrollTo()
        val master = onNodeWithTag("local_policy_enabled").fetchSemanticsNode().boundsInRoot
        val exclusion = onNodeWithText(label).fetchSemanticsNode().boundsInRoot
        assertTrue(exclusion.top >= master.bottom)
        onNode(
                isToggleable() and hasAnyAncestor(hasTestTag("local_excluded_apps_skip")),
                useUnmergedTree = true,
            )
            .performClick()
        assertEquals(listOf(false), saved)
        onNodeWithText("Enable local network rules?").assertDoesNotExist()
        onNodeWithText(label).assertExists()
    }

    @Test
    fun policyRowLabelTapOpensConfirmationAndSavesMaster() = composeExtension.use {
        val saved = mutableListOf<Boolean>()
        initScreen(policyActions = LocalPolicyActions(onEnabled = { saved.add(it) }))
        onNodeWithTag("local_policy_enabled").performScrollTo()
        onNode(
                hasText(copy(R.string.local_access_enable)) and
                    hasAnyAncestor(hasTestTag("local_policy_enabled")),
                useUnmergedTree = true,
            )
            .performTouchInput { click() }
        onNodeWithText("Enable local network rules?").assertExists()
        assertTrue(saved.isEmpty())
        onNodeWithText(copy(R.string.enable)).performClick()
        assertEquals(listOf(true), saved)
    }

    @Test
    fun excludedAppsRowLabelTapSavesWithoutConfirmation() = composeExtension.use {
        val saved = mutableListOf<Boolean>()
        initScreen(
            policyActions = LocalPolicyActions(onExcludedAppsSkipLocalRules = { saved.add(it) })
        )
        onNodeWithTag("local_excluded_apps_skip").performScrollTo()
        // Inject a pointer on the label, not a semantics action on the trailing switch.
        onNode(
                hasText("Excluded apps skip local rules") and
                    hasAnyAncestor(hasTestTag("local_excluded_apps_skip")),
                useUnmergedTree = true,
            )
            .performTouchInput { click() }
        assertEquals(listOf(false), saved)
        onNodeWithText("Enable local network rules?").assertDoesNotExist()
    }

    @Test
    fun savingHidesBothPolicySwitches() = composeExtension.use {
        initScreen(state = createDefaultUiState().copy(saving = true).toLc())
        onNodeWithTag("local_excluded_apps_skip").assertDoesNotExist()
        onNodeWithTag("local_policy_enabled").assertDoesNotExist()
        onNode(isToggleable(), useUnmergedTree = true).assertExists()
        // The remaining switch belongs to the independent connected bypass, not Local policy.
        onNodeWithText(copy(R.string.local_access_saving)).assertExists()
    }

    @Test
    fun dirtyEditorKeepsExclusionSwitchGatedWithoutDiscardingDraft() = composeExtension.use {
        val draft = LocalRuleDraft(UUID.randomUUID().toString(), name = "Unsaved printer")
        initScreen(
            state = createDefaultUiState().copy(editor = LocalEditorState(draft, draft)).toLc()
        )
        onNodeWithTag("local_excluded_apps_skip").assertDoesNotExist()
        onNodeWithText("Unsaved printer", useUnmergedTree = true).assertExists()
    }

    @Test
    fun unreadablePolicyDoesNotExposeAnEditableDefaultSwitch() = composeExtension.use {
        initScreen(state = createDefaultUiState().copy(policyReadable = false).toLc())
        onNodeWithTag("local_excluded_apps_skip").assertDoesNotExist()
    }

    @Test
    fun offAndConflictShowPersistedValueAndInlineError() = composeExtension.use {
        initScreen(
            state =
                createDefaultUiState()
                    .copy(
                        policy = LocalNetworkAccess(skipLocalRulesForExcludedApps = false),
                        error = R.string.local_access_conflict,
                    )
                    .toLc()
        )
        onNodeWithTag("local_excluded_apps_skip").performScrollTo()
        onNodeWithText("Excluded apps skip local rules").assertExists()
        onNode(
                isToggleable() and hasAnyAncestor(hasTestTag("local_excluded_apps_skip")),
                useUnmergedTree = true,
            )
            .assertIsOff()
        onNodeWithText(copy(R.string.local_access_conflict)).assertExists()
    }

    private val homeRule =
        LocalBypassRule(
            UUID.randomUUID(),
            "Home",
            true,
            listOf(checkNotNull(LocalCidr.parse("192.168.1.0/24").getOrNull())),
        )
    private val splitDns =
        SplitDnsPolicy(true, listOf("home."), HomeDnsResolver.parse("192.168.1.1"), homeRule.id)

    @Test
    fun splitDnsSummaryFollowsRulesAndUsesCallbacks() = composeExtension.use {
        val enabled = mutableListOf<Boolean>()
        var edits = 0
        var privateDns = 0
        initScreen(
            page = PolicySettingsPage.SplitDns,
            state =
                createDefaultUiState()
                    .copy(
                        policy = LocalNetworkAccess(rules = listOf(homeRule), splitDns = splitDns)
                    )
                    .toLc(),
            policyActions =
                LocalPolicyActions(
                    splitDns =
                        SplitDnsActions(
                            onEnabled = { enabled.add(it) },
                            onEdit = { edits++ },
                            onPrivateDnsSettings = { privateDns++ },
                        )
                ),
        )
        onNodeWithTag("split_dns_enabled").performScrollTo()
        onNodeWithTag("local_access_add_rule").assertDoesNotExist()
        onNodeWithTag("home_tunnel_add").assertDoesNotExist()
        onNodeWithText(copy(R.string.split_dns_enable)).assertExists()
        onNodeWithText(copy(R.string.split_dns_used_on_any_network)).assertExists()
        onNodeWithText("home").assertExists()
        onNodeWithText("home.").assertDoesNotExist()
        onNodeWithText("192.168.1.1").assertExists()
        onNode(
                isToggleable() and hasAnyAncestor(hasTestTag("split_dns_enabled")),
                useUnmergedTree = true,
            )
            .assertIsOn()
            .performClick()
        assertEquals(listOf(false), enabled)
        onNodeWithTag("split_dns_edit").performScrollTo().performClick()
        assertEquals(1, edits)
        onNodeWithText(copy(R.string.split_dns_private_dns)).performScrollTo().assertExists()
        onNodeWithTag("split_dns_private_dns_settings").performScrollTo().performClick()
        assertEquals(1, privateDns)
    }

    @Test fun splitDnsSummaryShouldExplainAndroid9Pause() = assertSplitDnsSummary(sdkInt = 28)

    @Test
    fun splitDnsSummaryShouldNotShowAndroid9NoteOnAndroid10() = assertSplitDnsSummary(sdkInt = 29)

    @Test
    fun splitDnsSummaryShouldNotShowAndroid9NoteOnCurrentAndroid() =
        assertSplitDnsSummary(sdkInt = 37)

    private fun assertSplitDnsSummary(sdkInt: Int) = composeExtension.use {
        val state =
            createDefaultUiState()
                .copy(
                    policy = LocalNetworkAccess(rules = listOf(homeRule), splitDns = splitDns),
                    status =
                        LocalNetworkStatus(
                            revision = 1uL,
                            observerAvailable = true,
                            forwarding = ForwardingAvailability.Active,
                            currentWifi = ConnectedWifi.Unknown(WifiUnknownReason.NotOnWifi),
                            rules = listOf(LocalRuleStatus(homeRule.id, LocalRuleState.Forwarding)),
                        ),
                )
        initScreen(state = state.toLc(), sdkInt = sdkInt, page = PolicySettingsPage.SplitDns)
        onNodeWithText(copy(R.string.local_access_forwarding)).assertDoesNotExist()
        onNodeWithText(copy(R.string.split_dns_used_on_any_network)).assertExists()
        val note = onNodeWithText(copy(R.string.split_dns_android_9_pause))
        if (sdkInt == 28) note.performScrollTo().assertIsDisplayed() else note.assertDoesNotExist()
    }

    @Test
    fun splitDnsSummaryGroupsDimLabelsWithBrightValues() = composeExtension.use {
        val state =
            createDefaultUiState()
                .copy(policy = LocalNetworkAccess(rules = listOf(homeRule), splitDns = splitDns))
        var expectedColors: Pair<Color, Color>? = null
        setContentWithTheme {
            val colors = MaterialTheme.colorScheme
            SideEffect { expectedColors = colors.onSurfaceVariant to colors.onSurface }
            LocalNetworkSharingScreen(
                state = state.toLc(),
                onBackClick = {},
                onLocalNetworkSharingEnable = {},
                sdkInt = 37,
                page = PolicySettingsPage.SplitDns,
            )
        }
        onNodeWithText("DNS path").assertDoesNotExist()
        val (labelColor, valueColor) = checkNotNull(expectedColors)
        val pairs =
            listOf(
                R.string.split_dns_domains to "home",
                R.string.split_dns_home_ip to "192.168.1.1",
                R.string.split_dns_connection to copy(R.string.home_dns_path_direct),
                R.string.split_dns_home_network to
                    "Home - " + copy(R.string.local_access_any_network),
            )
        val inSummary = hasAnyAncestor(hasTestTag("split_dns_summary"))
        pairs.forEach { (labelId, value) ->
            val label = onNode(hasText(copy(labelId)) and inSummary, useUnmergedTree = true)
            val text = onNode(hasText(value) and inSummary, useUnmergedTree = true)
            assertEquals(labelColor, label.renderedTextColor())
            assertEquals(valueColor, text.renderedTextColor())
            assertTrue(
                label.getUnclippedBoundsInRoot().bottom <= text.getUnclippedBoundsInRoot().top
            )
        }
    }

    @Test
    fun splitDnsEditorReplacesListsAndOwnsSaveAndCancel() = composeExtension.use {
        var saves = 0
        var closes = 0
        var localSaves = 0
        val draft =
            SplitDnsDraft.from(splitDns).copy(domains = listOf(SplitDnsDomainDraft("a", "HOME.")))
        initScreen(
            page = PolicySettingsPage.SplitDns,
            state =
                createDefaultUiState()
                    .copy(
                        policy = LocalNetworkAccess(rules = listOf(homeRule), splitDns = splitDns),
                        splitDnsEditor = SplitDnsEditorState(draft, SplitDnsDraft.from(splitDns)),
                    )
                    .toLc(),
            policyActions =
                LocalPolicyActions(
                    onSave = { localSaves++ },
                    splitDns = SplitDnsActions(onSave = { saves++ }, onClose = { closes++ }),
                ),
        )
        onNodeWithTag("local_policy_enabled").assertDoesNotExist()
        onNodeWithTag("local_excluded_apps_skip").assertDoesNotExist()
        onNodeWithTag("local_access_add_rule").assertDoesNotExist()
        onNodeWithTag("split_dns_enabled").assertDoesNotExist()
        val preview =
            InstrumentationRegistry.getInstrumentation()
                .targetContext
                .getString(R.string.split_dns_domain_preview, "home")
        onNodeWithText(preview).performScrollTo().assertExists()
        onNodeWithText("Home - " + copy(R.string.local_access_any_network)).assertExists()
        onNode(hasTestTag("split_dns_home_network") and hasClickAction()).assertDoesNotExist()
        val cancel = onNodeWithTag("split_dns_editor_cancel").getUnclippedBoundsInRoot()
        val save = onNodeWithTag("split_dns_save").getUnclippedBoundsInRoot()
        assertTrue(cancel.right < save.left)
        assertEquals(cancel.top, save.top)
        assertEquals(cancel.bottom, save.bottom)
        val cancelWidth = cancel.right - cancel.left
        val saveWidth = save.right - save.left
        assertTrue(abs((cancelWidth - saveWidth).value) <= 1f)
        assertTrue(save.bottom - save.top >= 48.dp)
        onNodeWithTag("home_dns_path").performScrollTo()
        onNodeWithText(copy(R.string.home_dns_path_direct)).assertIsDisplayed()
        onNode(hasTestTag("home_dns_path") and hasClickAction()).assertDoesNotExist()
        assertConnectionAnchorCentered(R.string.home_dns_path_direct)
        onNodeWithTag("split_dns_save").performClick()
        onNodeWithTag("split_dns_editor_cancel").performClick()
        assertEquals(1 to 1, saves to closes)
        assertEquals(0, localSaves)
    }

    @Test
    fun splitDnsWithoutConnectionsOffersSetupActionsOnly() = composeExtension.use {
        var newRule = false
        initScreen(
            page = PolicySettingsPage.SplitDns,
            policyActions = LocalPolicyActions(onEdit = { newRule = it == null }),
        )
        onNodeWithTag("split_dns_setup").assertIsDisplayed()
        onNodeWithTag("home_dns_path").assertDoesNotExist()
        onNodeWithTag("split_dns_save").assertDoesNotExist()
        onNodeWithTag("split_dns_add_local_rule").performClick()
        assertTrue(newRule)
        onNodeWithTag("split_dns_import_wireguard").performClick()
        onNodeWithText(copy(R.string.home_tunnel_paste)).assertIsDisplayed()
    }

    @Test
    fun invalidSavedSplitDnsCanOnlyBeRepairedInItsEditor() = composeExtension.use {
        var edits = 0
        initScreen(
            page = PolicySettingsPage.SplitDns,
            state =
                createDefaultUiState()
                    .copy(
                        policy =
                            LocalNetworkAccess(
                                rules = listOf(homeRule),
                                splitDns = SplitDnsPolicy(enabled = true),
                            )
                    )
                    .toLc(),
            policyActions = LocalPolicyActions(splitDns = SplitDnsActions(onEdit = { edits++ })),
        )
        onNodeWithText(copy(R.string.split_dns_policy_invalid)).assertExists()
        onNodeWithTag("local_policy_enabled").assertDoesNotExist()
        onNodeWithTag("local_access_add_rule").assertDoesNotExist()
        onNode(
                isToggleable() and hasAnyAncestor(hasTestTag("split_dns_enabled")),
                useUnmergedTree = true,
            )
            .assertIsNotEnabled()
        onNodeWithTag("split_dns_edit").performScrollTo().performClick()
        assertEquals(1, edits)
    }

    @Test
    fun splitDnsFreshTunnelNeedsOnlyADomain() = composeExtension.use {
        assertFreshSplitDns(listOf(), SplitDnsPathMode.Tunnel)
    }

    @Test
    fun splitDnsFreshLocalPreselectsTheOnlyRule() = composeExtension.use {
        assertFreshSplitDns(listOf(homeRule), SplitDnsPathMode.Local)
        onNodeWithTag("split_dns_home_network").performScrollTo().assertIsDisplayed()
        onNode(hasTestTag("split_dns_home_network") and hasClickAction()).assertDoesNotExist()
    }

    @Test
    fun splitDnsFreshBothShowsAutomaticAndAvailablePaths() = composeExtension.use {
        assertFreshSplitDns(listOf(homeRule), SplitDnsPathMode.Automatic)
        assertConnectionAnchorCentered(R.string.split_dns_path_automatic)
        onNodeWithTag("home_dns_path").performScrollTo().performClick()
        onNodeWithTag("home_dns_path_automatic").assertIsDisplayed()
        onNodeWithTag("home_dns_path_tunnel").assertIsDisplayed()
        onNodeWithTag("home_dns_path_direct").assertIsDisplayed()
    }

    private fun ComposeContext.assertConnectionAnchorCentered(value: Int) {
        val anchor = onNodeWithTag("home_dns_path").performScrollTo().getUnclippedBoundsInRoot()
        val text =
            onNode(
                    hasText(copy(value)) and hasAnyAncestor(hasTestTag("home_dns_path")),
                    useUnmergedTree = true,
                )
                .getUnclippedBoundsInRoot()
        onNodeWithText(copy(R.string.split_dns_connection)).assertExists()
        onNodeWithText("DNS path").assertDoesNotExist()
        val anchorCenter = (anchor.top + anchor.bottom) / 2f
        val textCenter = (text.top + text.bottom) / 2f
        assertTrue(abs((anchorCenter - textCenter).value) <= 1f)
    }

    private fun ComposeContext.assertFreshSplitDns(
        rules: List<LocalBypassRule>,
        path: SplitDnsPathMode,
    ) {
        val tunnel =
            HomeTunnel(
                id = UUID.randomUUID(),
                enabled = false,
                routedPrefixes = emptyList(),
                peer =
                    HomeTunnel.Peer(
                        listOf("192.168.1.0/24"),
                        "router.example",
                        51820,
                        List(32) { 1 },
                        null,
                    ),
                network = HomeTunnel.Network(listOf("10.5.0.2/32"), null, listOf("192.168.1.1")),
                secretRef = UUID.randomUUID(),
            )
        val policy =
            LocalNetworkAccess(
                rules = rules,
                homeTunnels =
                    listOf(tunnel).takeUnless { path == SplitDnsPathMode.Local }.orEmpty(),
                supportsSplitDnsPathModes = true,
            )
        val initial =
            SplitDnsDraft(
                enabled = true,
                path = path,
                homeResolver = "192.168.1.1".takeIf { path.usesTunnel }.orEmpty(),
                localRuleId = rules.singleOrNull()?.id?.toString(),
                homeTunnelId = tunnel.id.toString().takeIf { path.usesTunnel },
                explicitPathMode = true,
            )
        val draft = mutableStateOf(initial)
        setContentWithTheme {
            LocalNetworkSharingScreen(
                state =
                    createDefaultUiState()
                        .copy(
                            policy = policy,
                            splitDnsEditor =
                                SplitDnsEditorState(draft.value, initial, fresh = true),
                        )
                        .toLc(),
                onBackClick = {},
                onLocalNetworkSharingEnable = {},
                page = PolicySettingsPage.SplitDns,
                policyActions =
                    LocalPolicyActions(
                        splitDns = SplitDnsActions(onUpdate = { draft.value = it(draft.value) })
                    ),
            )
        }
        onNodeWithTag("split_dns_domain_0").assertIsDisplayed()
        onNodeWithTag("split_dns_save").assertIsNotEnabled()
        onNodeWithTag("split_dns_domain_0").performTextInput("home.arpa")
        if (path == SplitDnsPathMode.Local) {
            onNodeWithTag("split_dns_save").assertIsNotEnabled()
            onNodeWithTag("split_dns_home_ip").performScrollTo().performTextInput("192.168.1.1")
        }
        onNodeWithTag("split_dns_home_ip").performScrollTo().assertTextContains("192.168.1.1")
        val label =
            when (path) {
                SplitDnsPathMode.Local -> R.string.home_dns_path_direct
                SplitDnsPathMode.Tunnel -> R.string.home_dns_path_tunnel
                SplitDnsPathMode.Automatic -> R.string.split_dns_path_automatic
            }
        onNodeWithText(copy(label)).performScrollTo().assertIsDisplayed()
        onNodeWithTag("split_dns_save").assertIsEnabled()
    }

    @Test
    fun splitDnsInlineImportHasEditableResolverAndOneFooter() = composeExtension.use {
        val preview =
            HomeImportPreview(
                HomeImportDraft(UUID.randomUUID().toString()),
                listOf("192.168.1.0/24"),
                HomeImportPreview.Peer(listOf("192.168.1.0/24"), "router.example", 51820, null),
                HomeImportPreview.Network(
                    listOf("10.0.0.2/32"),
                    null,
                    listOf("192.168.1.1"),
                    emptyList(),
                ),
                amneziaWg = false,
                ignored = emptyList(),
            )
        val policy = LocalNetworkAccess(supportsSplitDnsPathModes = true)
        initScreen(
            page = PolicySettingsPage.WireGuard,
            state =
                createDefaultUiState()
                    .copy(
                        policy = policy,
                        homeEditor =
                            HomeTunnelEditor.Import(
                                UUID.randomUUID(),
                                HomeImportMode.Paste,
                                preview = preview,
                                routedPrefixes = preview.routedPrefixes,
                                useSplitDns = true,
                                splitDns =
                                    SplitDnsDraft(
                                        enabled = true,
                                        path = SplitDnsPathMode.Tunnel,
                                        homeResolver = "192.168.1.1",
                                        homeTunnelId = preview.draft.id,
                                        explicitPathMode = true,
                                    ),
                            ),
                    )
                    .toLc(),
        )
        onNodeWithTag("home_tunnel_use_split_dns").performScrollTo()
        onNodeWithTag("split_dns_domain_0").performScrollTo().assertIsDisplayed()
        onNodeWithTag("split_dns_home_ip").performScrollTo().assertTextContains("192.168.1.1")
        onNodeWithTag("split_dns_save").assertDoesNotExist()
        onNodeWithTag("home_tunnel_save").assertIsNotEnabled()
    }

    private class CameraPermissionRegistry : ActivityResultRegistry(), ActivityResultRegistryOwner {
        override val activityResultRegistry: ActivityResultRegistry
            get() = this

        val requests = mutableListOf<String>()
        private var lastRequest: Int? = null

        override fun <I, O> onLaunch(
            requestCode: Int,
            contract: ActivityResultContract<I, O>,
            input: I,
            options: ActivityOptionsCompat?,
        ) {
            requests.add(input as String)
            lastRequest = requestCode
        }

        fun answer(granted: Boolean) {
            assertTrue(dispatchResult(checkNotNull(lastRequest), granted))
            lastRequest = null
        }
    }
}

package net.mullvad.mullvadvpn.feature.lansharing.impl

import android.content.ActivityNotFoundException
import android.os.Build
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.compose.animation.AnimatedVisibilityScope
import androidx.compose.animation.SharedTransitionScope
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Info
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.tooling.preview.Preview
import androidx.compose.ui.tooling.preview.PreviewParameter
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.compose.dropUnlessResumed
import kotlin.text.appendLine
import kotlinx.coroutines.launch
import net.mullvad.mullvadvpn.core.Navigator
import net.mullvad.mullvadvpn.feature.lansharing.api.LocalNetworkSharingNavKey
import net.mullvad.mullvadvpn.feature.lansharing.api.SplitDnsNavKey
import net.mullvad.mullvadvpn.lib.common.Lc
import net.mullvad.mullvadvpn.lib.common.compose.CollectSideEffectWithLifecycle
import net.mullvad.mullvadvpn.lib.common.compose.rememberLocationAccess
import net.mullvad.mullvadvpn.lib.common.compose.showSnackbarImmediately
import net.mullvad.mullvadvpn.lib.common.compose.unlessIsDetail
import net.mullvad.mullvadvpn.lib.common.util.CreateVpnProfile
import net.mullvad.mullvadvpn.lib.common.util.openNetworkSettings
import net.mullvad.mullvadvpn.lib.common.util.removeHtmlTags
import net.mullvad.mullvadvpn.lib.model.FeatureIndicator
import net.mullvad.mullvadvpn.lib.model.PrepareError
import net.mullvad.mullvadvpn.lib.ui.component.Accordion
import net.mullvad.mullvadvpn.lib.ui.component.ScaffoldWithSmallTopBar
import net.mullvad.mullvadvpn.lib.ui.component.annotatedStringResource
import net.mullvad.mullvadvpn.lib.ui.component.button.NavigateBackIconButton
import net.mullvad.mullvadvpn.lib.ui.component.button.NavigateCloseIconButton
import net.mullvad.mullvadvpn.lib.ui.component.drawVerticalScrollbar
import net.mullvad.mullvadvpn.lib.ui.component.listitem.SwitchListItem
import net.mullvad.mullvadvpn.lib.ui.component.permission.rememberLocalAccessRequest
import net.mullvad.mullvadvpn.lib.ui.component.permission.rememberWifiNamesRequest
import net.mullvad.mullvadvpn.lib.ui.component.text.ScreenDescription
import net.mullvad.mullvadvpn.lib.ui.designsystem.MullvadCircularProgressIndicatorLarge
import net.mullvad.mullvadvpn.lib.ui.tag.LOCAL_NETWORK_SHARING_SCREEN_TEST_TAG
import net.mullvad.mullvadvpn.lib.ui.theme.AppTheme
import net.mullvad.mullvadvpn.lib.ui.theme.Dimens
import net.mullvad.mullvadvpn.lib.ui.theme.color.AlphaScrollbar
import org.koin.androidx.compose.koinViewModel
import org.koin.core.parameter.parametersOf

@Preview("Loading|Disabled|Enabled")
@Composable
private fun PreviewLocalNetworkSharingScreen(
    @PreviewParameter(LocalNetworkSharingUiStatePreviewParameterProvider::class)
    state: Lc<Boolean, LocalNetworkSharingUiState>
) {
    AppTheme {
        LocalNetworkSharingScreen(
            state = state,
            onLocalNetworkSharingEnable = { _ -> },
            onBackClick = {},
        )
    }
}

enum class PolicySettingsPage(val title: Int) {
    Local(R.string.local_network_sharing),
    WireGuard(R.string.wireguard_settings_title),
    SplitDns(R.string.split_dns_title),
}

@Composable
internal fun SharedTransitionScope.LocalNetworkSharing(
    navigator: Navigator,
    isModal: Boolean,
    animatedVisibilityScope: AnimatedVisibilityScope,
    page: PolicySettingsPage = PolicySettingsPage.Local,
) {
    val viewModel = koinViewModel<LocalNetworkSharingViewModel> { parametersOf(isModal) }
    val state by viewModel.uiState.collectAsStateWithLifecycle()
    val requestAccess = rememberLocalAccessRequest()
    val requestLocation = rememberWifiNamesRequest()
    val location by rememberLocationAccess()
    val context = LocalContext.current
    val snackbarHostState = remember { SnackbarHostState() }
    CollectLocalNetworkSharingEffects(
        viewModel,
        requestAccess,
        requestLocation,
        snackbarHostState,
    )

    val actions =
        LocalPolicyActions(
            onEnabled = viewModel::setPolicyEnabled,
            onExcludedAppsSkipLocalRules = viewModel::setExcludedAppsSkipLocalRules,
            onEdit = viewModel::edit,
            onUpdate = viewModel.ruleEditor::updateDraft,
            onSave = viewModel::save,
            onClose = viewModel.ruleEditor::close,
            onDiscard = viewModel.ruleEditor::discard,
            onKeep = viewModel.ruleEditor::keepEditing,
            onDelete = viewModel::delete,
            onRequestDelete = viewModel::requestDelete,
            onCancelDelete = { viewModel.requestDelete(null) },
            onConnectedWifi = viewModel::useConnectedWifi,
            onRequestAccess = requestAccess,
            onOpenSplitDns = { navigator.navigate(SplitDnsNavKey) },
            onEditLocalRules = { navigator.navigate(LocalNetworkSharingNavKey()) },
            home = viewModel::onHomeTunnel,
            splitDns =
                SplitDnsActions(
                    onEnabled = { viewModel.onSplitDns(SplitDnsAction.Enabled(it)) },
                    onEdit = { viewModel.onSplitDns(SplitDnsAction.Edit) },
                    onUpdate = { viewModel.onSplitDns(SplitDnsAction.Update(it)) },
                    onSave = { viewModel.onSplitDns(SplitDnsAction.Save) },
                    onClose = { viewModel.onSplitDns(SplitDnsAction.Close) },
                    onDiscard = { viewModel.onSplitDns(SplitDnsAction.Discard) },
                    onKeep = { viewModel.onSplitDns(SplitDnsAction.Keep) },
                    onPrivateDnsSettings = { context.openNetworkSettings() },
                    onRetry = { viewModel.onSplitDns(SplitDnsAction.Retry) },
                ),
        )

    LocalNetworkSharingScreen(
        state = state,
        modifier =
            if (page == PolicySettingsPage.Local) {
                Modifier.testTag(LOCAL_NETWORK_SHARING_SCREEN_TEST_TAG)
                    .sharedBounds(
                        rememberSharedContentState(key = FeatureIndicator.LAN_SHARING),
                        animatedVisibilityScope = animatedVisibilityScope,
                    )
            } else Modifier,
        onLocalNetworkSharingEnable = viewModel::setLocalNetworkSharingEnabled,
        onBackClick = dropUnlessResumed { navigator.goBack() },
        policyActions = actions,
        page = page,
        snackbarHostState = snackbarHostState,
        onRequestHomeLocation = requestLocation,
        homeLocationMissing = !location.wifiNames,
    )
}

@Composable
private fun CollectLocalNetworkSharingEffects(
    viewModel: LocalNetworkSharingViewModel,
    requestAccess: (Boolean) -> Unit,
    requestWifiNames: () -> Unit,
    snackbarHostState: SnackbarHostState,
) {
    val resources = LocalResources.current
    val createVpnProfile =
        rememberLauncherForActivityResult(CreateVpnProfile(), viewModel::createVpnProfileResult)
    CollectSideEffectWithLifecycle(viewModel.uiSideEffect) { effect ->
        when (effect) {
            is LocalNetworkSharingSideEffect.RequestLocalAccess -> requestAccess(effect.needsWifi)
            LocalNetworkSharingSideEffect.RequestWifiNames -> requestWifiNames()
            is LocalNetworkSharingSideEffect.NotPrepared ->
                when (val error = effect.error) {
                    is PrepareError.NotPrepared -> {
                        if (!viewModel.markVpnPermissionLaunched(error)) {
                            return@CollectSideEffectWithLifecycle
                        }
                        try {
                            createVpnProfile.launch(error.prepareIntent)
                        } catch (_: ActivityNotFoundException) {
                            viewModel.vpnPermissionLaunchFailed()
                            launch {
                                snackbarHostState.showSnackbarImmediately(
                                    message =
                                        resources.getString(R.string.vpn_dialog_activity_not_found)
                                )
                            }
                        }
                    }
                    PrepareError.OtherLegacyAlwaysOnVpn ->
                        launch {
                            snackbarHostState.showSnackbarImmediately(
                                message =
                                    resources.getString(
                                        R.string.legacy_always_on_vpn_error_notification_content
                                    )
                            )
                        }
                    is PrepareError.OtherAlwaysOnApp ->
                        launch {
                            snackbarHostState.showSnackbarImmediately(
                                message =
                                    resources
                                        .getString(
                                            R.string.always_on_vpn_error_notification_content,
                                            error.appName,
                                        )
                                        .removeHtmlTags()
                            )
                        }
                }
            LocalNetworkSharingSideEffect.PermissionDenied ->
                launch {
                    snackbarHostState.showSnackbarImmediately(
                        message = resources.getString(R.string.vpn_permission_denied_error)
                    )
                }
        }
    }
}

@Composable
fun LocalNetworkSharingScreen(
    state: Lc<Boolean, LocalNetworkSharingUiState>,
    onLocalNetworkSharingEnable: (enable: Boolean) -> Unit,
    onBackClick: () -> Unit,
    modifier: Modifier = Modifier,
    policyActions: LocalPolicyActions = LocalPolicyActions(),
    sdkInt: Int = Build.VERSION.SDK_INT,
    page: PolicySettingsPage = PolicySettingsPage.Local,
    snackbarHostState: SnackbarHostState = remember { SnackbarHostState() },
    onRequestHomeLocation: () -> Unit = {},
    homeLocationMissing: Boolean = false,
) {
    val content = (state as? Lc.Content)?.value
    val editing = content?.editing == true
    val saving = content?.saving == true
    val homeEditor = content?.homeEditor
    val hasLocalDraft = content?.editor?.draft != null
    val splitEditor = content?.splitDnsEditor
    val freshSplitDns =
        page == PolicySettingsPage.SplitDns && content?.needsFreshSplitDnsEditor == true
    LaunchedEffect(freshSplitDns) {
        if (freshSplitDns) policyActions.splitDns.onEdit()
    }
    val screenActions =
        policyActions.copy(splitDns = policyActions.splitDns.withExit(splitEditor, onBackClick))
    val closeEditor = { screenActions.closeEditor(homeEditor, hasLocalDraft) }
    val onBack = { if (editing) closeEditor() else onBackClick() }
    BackHandler(enabled = editing) {
        if (!saving) closeEditor()
    }
    ScaffoldWithSmallTopBar(
        appBarTitle = stringResource(homeEditor.titleFor(page, splitEditor)),
        snackbarHostState = snackbarHostState,
        modifier = modifier,
        navigationIcon = {
            if (state.isModal() && homeEditor !is HomeTunnelEditor.Conditions) {
                NavigateCloseIconButton(enabled = !saving, onNavigateClose = onBack)
            } else {
                unlessIsDetail {
                    NavigateBackIconButton(enabled = !saving, onNavigateBack = onBack)
                }
            }
        },
        bottomBar = {
            if (content != null && editing && homeEditor == null) {
                LocalRuleEditorActions(content, screenActions)
            }
        },
    ) { contentModifier ->
        if (content != null && homeEditor != null) {
            HomeTunnelEditorPane(
                editor = homeEditor,
                state = content,
                onAction = policyActions.home,
                onClose = onBack,
                modifier = contentModifier,
                locationMissing = homeLocationMissing,
                onRequestLocation = onRequestHomeLocation,
            )
        } else {
            PolicySettingsBody(
                state,
                page,
                screenActions,
                sdkInt,
                onLocalNetworkSharingEnable,
                contentModifier,
                homeLocationMissing,
                onRequestHomeLocation,
            )
        }
    }
}

private fun LocalPolicyActions.closeEditor(editor: HomeTunnelEditor?, hasLocalDraft: Boolean) {
    when (editor) {
        is HomeTunnelEditor.Import -> home(HomeTunnelAction.CancelImport(editor.requestId))
        is HomeTunnelEditor.Routes -> home(HomeTunnelAction.CloseRoutes)
        is HomeTunnelEditor.Conditions -> home(HomeTunnelAction.CloseConditions)
        null -> if (hasLocalDraft) onClose() else splitDns.onClose()
    }
}

private fun SplitDnsActions.withExit(
    editor: SplitDnsEditorState?,
    onBack: () -> Unit,
): SplitDnsActions =
    copy(
        onClose = {
            onClose()
            if (editor?.fresh == true && !editor.dirty) onBack()
        },
        onDiscard = {
            onDiscard()
            if (editor?.fresh == true) onBack()
        },
    )

@Composable
private fun PolicySettingsBody(
    state: Lc<Boolean, LocalNetworkSharingUiState>,
    page: PolicySettingsPage,
    policyActions: LocalPolicyActions,
    sdkInt: Int,
    onLocalNetworkSharingEnable: (Boolean) -> Unit,
    modifier: Modifier,
    homeLocationMissing: Boolean,
    onRequestHomeLocation: () -> Unit,
) {
    val content = (state as? Lc.Content)?.value
    if (page == PolicySettingsPage.SplitDns && content?.showSplitDnsSetup == true) {
        Box(modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
            if (content.policyReadable) {
                SplitDnsEmptyState(content, policyActions)
            } else {
                SplitDnsLoadFailed(content.saving, policyActions.splitDns.onRetry)
            }
        }
        return
    }
    val scrollState = rememberScrollState()
    Column(modifier = modifier) {
        Column(
            horizontalAlignment = Alignment.CenterHorizontally,
            modifier =
                Modifier.weight(1f)
                    .drawVerticalScrollbar(
                        state = scrollState,
                        color = MaterialTheme.colorScheme.onSurface.copy(alpha = AlphaScrollbar),
                    )
                    .verticalScroll(state = scrollState),
        ) {
            when (state) {
                is Lc.Loading -> Loading()
                is Lc.Content -> {
                    if (page == PolicySettingsPage.Local) {
                        LocalNetworkSharingContent(
                            state.value,
                            onLocalNetworkSharingEnable,
                            policyActions,
                        )
                    } else {
                        TunnelPolicyContent(
                            page,
                            state.value,
                            policyActions,
                            sdkInt,
                            homeLocationMissing,
                            onRequestHomeLocation,
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun LocalNetworkSharingContent(
    state: LocalNetworkSharingUiState,
    onLanSharingEnabled: (enable: Boolean) -> Unit,
    policyActions: LocalPolicyActions,
) {
    Column(modifier = Modifier.fillMaxWidth().padding(horizontal = Dimens.sideMarginNew)) {
        Image(
            contentScale = ContentScale.FillWidth,
            modifier =
                Modifier.widthIn(max = Dimens.settingsDetailsImageMaxWidth)
                    .fillMaxWidth()
                    .align(Alignment.CenterHorizontally),
            painter = painterResource(id = R.drawable.local_network_sharing_illustration),
            contentDescription = stringResource(R.string.local_network_sharing),
        )

        Text(
            text = stringResource(R.string.local_access_connected_title),
            style = MaterialTheme.typography.titleMedium,
            modifier = Modifier.padding(top = Dimens.mediumPadding),
        )
        ScreenDescription(
            modifier = Modifier.padding(vertical = Dimens.mediumPadding),
            text =
                buildAnnotatedString {
                    appendLine(annotatedStringResource(R.string.local_network_sharing_info))
                    appendLine()
                    append(
                        annotatedStringResource(
                            R.string.local_network_sharing_info_block_connections_warning
                        )
                    )
                    appendLine()
                    appendLine()
                    append(annotatedStringResource(R.string.local_network_sharing_info2))
                },
        )

        var expandedState by rememberSaveable { mutableStateOf(false) }

        Accordion(
            title = stringResource(R.string.how_it_works),
            expandedText =
                buildAnnotatedString {
                    appendLine(annotatedStringResource(R.string.local_access_connected_details))
                    appendLine()
                    append(annotatedStringResource(R.string.local_network_sharing_info4))
                    appendLine()
                    append(annotatedStringResource(R.string.local_network_sharing_ip_ranges))
                },
            icon = Icons.Rounded.Info,
            iconContentDescription = stringResource(R.string.info),
            isExpanded = expandedState,
            onClick = { expandedState = !expandedState },
        )

        SwitchListItem(
            modifier = Modifier.padding(vertical = Dimens.screenBottomMarginNew),
            title = stringResource(R.string.local_access_connected_enable),
            isToggled = state.lanSharingEnabled,
            onCellClicked = onLanSharingEnabled,
        )
        HorizontalDivider(modifier = Modifier.padding(bottom = Dimens.mediumPadding))
        LocalPolicyControls(state, policyActions)
    }
}

@Composable
private fun TunnelPolicyContent(
    page: PolicySettingsPage,
    state: LocalNetworkSharingUiState,
    actions: LocalPolicyActions,
    sdkInt: Int,
    homeLocationMissing: Boolean,
    onRequestHomeLocation: () -> Unit,
) {
    Column(
        Modifier.fillMaxWidth().padding(horizontal = Dimens.sideMarginNew),
        verticalArrangement = Arrangement.spacedBy(Dimens.smallPadding),
    ) {
        when {
            page == PolicySettingsPage.WireGuard -> {
                PolicyStatusMessage(state)
                if (state.policyEditable || state.splitDnsRepairable)
                    HomeTunnelSection(
                        state,
                        actions.home,
                        actions.onOpenSplitDns,
                        homeLocationMissing,
                        onRequestHomeLocation,
                    )
            }
            page == PolicySettingsPage.SplitDns -> {
                SplitDnsScreenContent(state, actions, sdkInt)
            }
        }
    }
    if (page == PolicySettingsPage.SplitDns) SplitDnsDiscardConfirmation(state, actions.splitDns)
}

@Composable
private fun Loading() {
    MullvadCircularProgressIndicatorLarge()
}

private fun HomeTunnelEditor?.titleFor(
    page: PolicySettingsPage,
    splitEditor: SplitDnsEditorState?,
): Int =
    when (this) {
        is HomeTunnelEditor.Import ->
            if (preview != null) R.string.home_tunnel_review else page.title
        is HomeTunnelEditor.Routes -> R.string.home_tunnel_edit_ranges
        is HomeTunnelEditor.Conditions -> R.string.home_conditions_title
        null ->
            if (splitEditor?.draft != null && !splitEditor.fresh) R.string.split_dns_edit
            else page.title
    }

private fun Lc<Boolean, LocalNetworkSharingUiState>.isModal() =
    when (this) {
        is Lc.Loading -> this.value
        is Lc.Content -> this.value.isModal
    }

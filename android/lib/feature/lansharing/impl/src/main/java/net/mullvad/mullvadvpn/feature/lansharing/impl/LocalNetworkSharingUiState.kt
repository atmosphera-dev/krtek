package net.mullvad.mullvadvpn.feature.lansharing.impl

import net.mullvad.mullvadvpn.lib.model.HomeTunnelStatus
import net.mullvad.mullvadvpn.lib.model.LocalNetworkAccess
import net.mullvad.mullvadvpn.lib.model.LocalNetworkStatus
import net.mullvad.mullvadvpn.lib.model.SplitDnsPolicy

data class LocalNetworkSharingUiState(
    val lanSharingEnabled: Boolean,
    val isModal: Boolean = false,
    val policy: LocalNetworkAccess = LocalNetworkAccess(),
    val policyReadable: Boolean = true,
    val status: LocalNetworkStatus? = null,
    val editor: LocalEditorState = LocalEditorState(),
    val saving: Boolean = false,
    val error: Int? = null,
    val deleteTarget: LocalRuleDeleteTarget? = null,
    val splitDnsEditor: SplitDnsEditorState = SplitDnsEditorState(),
    val homeEditor: HomeTunnelEditor? = null,
    val homeTunnelStatus: HomeTunnelStatus? = null,
) {
    val editing: Boolean
        get() = editor.draft != null || splitDnsEditor.draft != null || homeEditor != null

    val policyEditable: Boolean
        get() = policyReadable && policy.validationError() == null

    internal val hasSplitDnsConnection: Boolean
        get() = policy.rules.isNotEmpty() || policy.homeTunnels.isNotEmpty()

    internal val needsFreshSplitDnsEditor: Boolean
        get() = canSetUpSplitDns && editor.draft == null && homeEditor == null

    private val canSetUpSplitDns: Boolean
        get() = policyEditable && policy.splitDns == SplitDnsPolicy() && hasSplitDnsConnection

    internal val showSplitDnsSetup: Boolean
        get() = !policyReadable || (!hasSplitDnsConnection && !editing)

    /** Only the DNS part is invalid: its editor may repair it, nothing else is invented. */
    val splitDnsRepairable: Boolean
        get() = policyReadable && policy.hasRepairableSplitDns

    // Nested policy, observation and draft fields are not part of the diagnostic contract.
    override fun toString() =
        "LocalNetworkSharingUiState(editing=$editing, saving=$saving, error=$error)"
}

internal val LocalNetworkAccess.hasRepairableSplitDns: Boolean
    get() = validationError() != null && copy(splitDns = SplitDnsPolicy()).validationError() == null

internal val LocalNetworkAccess.needsSplitDnsConnectionRepair: Boolean
    get() = rules.isEmpty() && homeTunnels.isEmpty() && hasRepairableSplitDns

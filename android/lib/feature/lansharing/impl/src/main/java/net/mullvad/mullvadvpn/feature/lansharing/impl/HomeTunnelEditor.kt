package net.mullvad.mullvadvpn.feature.lansharing.impl

import java.io.InputStream
import java.util.UUID
import net.mullvad.mullvadvpn.lib.model.HomeImportError
import net.mullvad.mullvadvpn.lib.model.HomeImportPreview
import net.mullvad.mullvadvpn.lib.model.HomeImportSource
import net.mullvad.mullvadvpn.lib.model.HomeTunnel
import net.mullvad.mullvadvpn.lib.model.LocalNetworkAccess

enum class HomeImportMode {
    Paste,
    Document,
    Manual,
    Scan,
}

/** In-memory only. Neither input credentials nor an import handle goes into Android saved state. */
sealed interface HomeTunnelEditor {
    data class Import(
        val requestId: UUID,
        val mode: HomeImportMode,
        val previewLoading: Boolean = false,
        val preview: HomeImportPreview? = null,
        val routedPrefixes: List<String> = emptyList(),
        val failure: HomeImportError? = null,
        val scan: HomeScanProgress? = null,
        val useSplitDns: Boolean = false,
        val splitDns: SplitDnsDraft? = null,
    ) : HomeTunnelEditor {
        val canConfirm: Boolean
            get() =
                preview != null &&
                    failure != HomeImportError.PreviewExpired &&
                    failure != HomeImportError.PolicyChanged

        val canScan: Boolean
            get() =
                mode == HomeImportMode.Scan && preview == null && !previewLoading && failure == null

        override fun toString() = "HomeTunnelEditor.Import(mode=$mode, failure=$failure)"
    }

    data class Routes(
        internal val installed: HomeTunnel,
        val routedPrefixes: List<String> = installed.routedPrefixes,
        val confirmDiscard: Boolean = false,
    ) : HomeTunnelEditor {
        val dirty: Boolean
            get() = routedPrefixes != installed.routedPrefixes

        override fun toString() = "HomeTunnelEditor.Routes(dirty=$dirty)"
    }

    data class Conditions(
        internal val expected: LocalNetworkAccess,
        val draft: HomeConditionsDraft,
        val confirmDiscard: Boolean = false,
    ) : HomeTunnelEditor {
        val dirty: Boolean
            get() =
                !draft.savesSameAs(
                    HomeConditionsDraft.from(expected.homeTunnels.single().conditions)
                )
    }
}

/** How much of a series of QR codes is read. The parts themselves never go into any state. */
data class HomeScanProgress(val read: Int, val total: Int, val differentLink: Boolean = false)

sealed interface HomeTunnelAction {
    sealed interface Import : HomeTunnelAction

    sealed interface Condition : HomeTunnelAction

    data class Enabled(val profile: HomeTunnel, val enabled: Boolean) : HomeTunnelAction

    data class RouteThroughMullvad(val expected: LocalNetworkAccess, val enabled: Boolean) :
        HomeTunnelAction

    data class EditRoutes(val profile: HomeTunnel) : HomeTunnelAction

    data class EditConditions(val profile: HomeTunnel) : Condition

    class UpdateConditions(val update: (HomeConditionsDraft) -> HomeConditionsDraft) : Condition

    data object SaveConditions : Condition

    data object CloseConditions : Condition

    data object DiscardConditions : Condition

    data object KeepConditions : Condition

    data class Delete(val expected: LocalNetworkAccess) : HomeTunnelAction

    data class UpdateRoutes(val prefixes: List<String>) : HomeTunnelAction

    data object SaveRoutes : HomeTunnelAction

    data object CloseRoutes : HomeTunnelAction

    data object DiscardRoutes : HomeTunnelAction

    data object KeepRoutes : HomeTunnelAction

    data class BeginImport(val mode: HomeImportMode) : HomeTunnelAction

    class PreviewText(val requestId: UUID, val text: String) : Import

    class ScannedCode(val requestId: UUID, val text: String) : Import

    class PreviewDocument(val requestId: UUID, val open: () -> InputStream?) : Import

    class PreviewManual(val requestId: UUID, val source: HomeImportSource.Manual) : Import

    data class ConfirmImport(val requestId: UUID) : Import

    data class UseSplitDns(val requestId: UUID, val enabled: Boolean) : Import

    class EditSplitDns(val requestId: UUID, val update: (SplitDnsDraft) -> SplitDnsDraft) : Import

    data class CancelImport(val requestId: UUID) : Import
}

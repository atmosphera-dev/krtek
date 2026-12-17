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
    ) : HomeTunnelEditor {
        val canConfirm: Boolean
            get() = preview != null && (failure == null || failure == HomeImportError.InvalidInput)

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
}

sealed interface HomeTunnelAction {
    sealed interface Import : HomeTunnelAction

    data class Enabled(val profile: HomeTunnel, val enabled: Boolean) : HomeTunnelAction

    data class RouteThroughMullvad(val expected: LocalNetworkAccess, val enabled: Boolean) :
        HomeTunnelAction

    data class EditRoutes(val profile: HomeTunnel) : HomeTunnelAction

    data class Delete(val expected: LocalNetworkAccess) : HomeTunnelAction

    data class UpdateRoutes(val prefixes: List<String>) : HomeTunnelAction

    data object SaveRoutes : HomeTunnelAction

    data object CloseRoutes : HomeTunnelAction

    data object DiscardRoutes : HomeTunnelAction

    data object KeepRoutes : HomeTunnelAction

    data class BeginImport(val mode: HomeImportMode) : HomeTunnelAction

    class PreviewText(val requestId: UUID, val text: String) : Import

    class PreviewDocument(val requestId: UUID, val open: () -> InputStream?) : Import

    class PreviewManual(val requestId: UUID, val source: HomeImportSource.Manual) : Import

    data class ConfirmImport(val requestId: UUID) : Import

    data class CancelImport(val requestId: UUID) : Import
}

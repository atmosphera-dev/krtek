package net.mullvad.mullvadvpn.lib.repository

import arrow.core.Either
import arrow.core.merge
import java.io.InputStream
import java.net.InetAddress
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import net.mullvad.mullvadvpn.lib.grpc.ManagementService
import net.mullvad.mullvadvpn.lib.model.Constraint
import net.mullvad.mullvadvpn.lib.model.CustomDnsOptions
import net.mullvad.mullvadvpn.lib.model.DefaultDnsOptions
import net.mullvad.mullvadvpn.lib.model.DnsOptions
import net.mullvad.mullvadvpn.lib.model.DnsState
import net.mullvad.mullvadvpn.lib.model.HomeImportConfirmation
import net.mullvad.mullvadvpn.lib.model.HomeImportDraft
import net.mullvad.mullvadvpn.lib.model.HomeImportError
import net.mullvad.mullvadvpn.lib.model.HomeImportPreview
import net.mullvad.mullvadvpn.lib.model.HomeImportSource
import net.mullvad.mullvadvpn.lib.model.LocalNetworkAccess
import net.mullvad.mullvadvpn.lib.model.Mtu
import net.mullvad.mullvadvpn.lib.model.ObfuscationMode
import net.mullvad.mullvadvpn.lib.model.Port
import net.mullvad.mullvadvpn.lib.model.QuantumResistantState
import net.mullvad.mullvadvpn.lib.model.Settings

@Suppress("TooManyFunctions")
class SettingsRepository(
    private val managementService: ManagementService,
    dispatcher: CoroutineDispatcher = Dispatchers.IO,
) {
    private val homeImport = HomeImportInputReader(dispatcher)
    private val homePreviewMutex = Mutex()

    val localNetworkStatus
        get() = managementService.localNetworkStatus

    val homeTunnelStatus
        get() = managementService.homeTunnelStatus

    private val lockdown = MutableStateFlow<Boolean?>(null)
    val vpnLockdown = lockdown.asStateFlow()

    fun updateVpnLockdown(enabled: Boolean?) {
        lockdown.value = enabled
    }

    private val localEditorLock = Any()
    private var localEditors = 0
    private val editorRequests = MutableStateFlow(LocalNetworkEditorRequest(0L, false))
    val localNetworkEditorRequests: StateFlow<LocalNetworkEditorRequest> =
        editorRequests.asStateFlow()
    val localNetworkEditorDemand: Flow<Boolean> =
        editorRequests.map { it.wanted }.distinctUntilChanged()

    fun acknowledgeLocalNetworkEditor(generation: Long, minimumSequence: Long) =
        managementService.acknowledgeLocalNetworkEditor(generation, minimumSequence)

    suspend fun observeLocalNetworkForEditor(): Nothing {
        val generation =
            synchronized(localEditorLock) {
                if (localEditors == 0) {
                    val next = managementService.beginLocalNetworkEditor().merge()
                    editorRequests.value = LocalNetworkEditorRequest(next, true)
                }
                localEditors++
                editorRequests.value.generation
            }
        try {
            awaitCancellation()
        } finally {
            synchronized(localEditorLock) {
                localEditors--
                if (localEditors == 0) {
                    managementService.endLocalNetworkEditor(generation)
                    editorRequests.value = LocalNetworkEditorRequest(generation, false)
                }
            }
        }
    }

    val settingsUpdates: StateFlow<Settings?> =
        managementService.settings.stateIn(
            CoroutineScope(dispatcher),
            SharingStarted.WhileSubscribed(),
            null,
        )

    suspend fun setDnsOptions(
        state: DnsState,
        dnsList: List<InetAddress>,
        contentBlockersOptions: DefaultDnsOptions,
    ) =
        managementService.setDnsOptions(
            DnsOptions(
                state = state,
                customOptions = CustomDnsOptions(ArrayList(dnsList)),
                defaultOptions = contentBlockersOptions,
            )
        )

    suspend fun updateContentBlockers(update: (DefaultDnsOptions) -> DefaultDnsOptions) =
        managementService.updateDnsContentBlockers(update)

    suspend fun setDnsState(state: DnsState) = managementService.setDnsState(state)

    suspend fun deleteCustomDns(index: Int) = managementService.deleteCustomDns(index)

    suspend fun setCustomDns(index: Int, address: InetAddress) =
        managementService.setCustomDns(index, address)

    suspend fun addCustomDns(address: InetAddress) = managementService.addCustomDns(address)

    suspend fun setCustomWireguardPort(port: Constraint<Port>) =
        managementService.setWireguardObfuscationPort(port)

    suspend fun setCustomUdp2TcpObfuscationPort(constraint: Constraint<Port>) =
        managementService.setUdp2TcpObfuscationPort(constraint)

    suspend fun setCustomShadowsocksObfuscationPort(constraint: Constraint<Port>) =
        managementService.setShadowsocksObfuscationPort(constraint)

    suspend fun setCustomLwoObfuscationPort(constraint: Constraint<Port>) =
        managementService.setLwoObfuscationPort(constraint)

    suspend fun setWireguardMtu(mtu: Mtu) = managementService.setWireguardMtu(mtu.value)

    suspend fun resetWireguardMtu() = managementService.resetWireguardMtu()

    suspend fun setWireguardQuantumResistant(value: QuantumResistantState) =
        managementService.setWireguardQuantumResistant(value)

    suspend fun setObfuscation(value: ObfuscationMode) = managementService.setObfuscation(value)

    suspend fun setLocalNetworkSharing(isEnabled: Boolean) =
        managementService.setAllowLan(isEnabled)

    suspend fun setLocalNetworkAccess(
        policy: LocalNetworkAccess,
        expected: LocalNetworkAccess? = null,
    ) = managementService.setLocalNetworkAccess(policy, expected)

    suspend fun deleteHomeTunnel(expected: LocalNetworkAccess) =
        managementService.deleteHomeTunnel(expected)

    suspend fun previewHomeImport(manual: HomeImportSource.Manual) =
        previewHomeImportProtected(manual)

    suspend fun previewHomeImport(paste: String): Either<HomeImportError, HomeImportPreview> =
        homeImport.fromPaste(paste, ::previewHomeImportProtected)

    suspend fun previewHomeImport(
        openDocument: () -> InputStream?
    ): Either<HomeImportError, HomeImportPreview> =
        homeImport.fromDocument(openDocument, ::previewHomeImportProtected)

    private suspend fun previewHomeImportProtected(
        source: HomeImportSource
    ): Either<HomeImportError, HomeImportPreview> {
        val caller = currentCoroutineContext()
        return homePreviewMutex.withLock {
            var received: HomeImportDraft? = null
            var transferred = false
            try {
                val result =
                    withContext(NonCancellable) {
                        caller.ensureActive()
                        managementService.previewHomeImport(source).also { result ->
                            // Record custody before returning across the context boundary.
                            received = result.getOrNull()?.draft
                        }
                    }
                caller.ensureActive()
                transferred = true
                result
            } finally {
                if (!transferred) {
                    received?.let { draft ->
                        // Release before another preview can replace the daemon's single draft.
                        withContext(NonCancellable) { managementService.cancelHomeImport(draft) }
                    }
                }
            }
        }
    }

    suspend fun confirmHomeImport(confirmation: HomeImportConfirmation) =
        managementService.confirmHomeImport(confirmation)

    suspend fun cancelHomeImport(draft: HomeImportDraft) = managementService.cancelHomeImport(draft)

    suspend fun setDaitaEnabled(enabled: Boolean) = managementService.setDaitaEnabled(enabled)

    suspend fun setIpv6Enabled(enabled: Boolean) = managementService.setIpv6Enabled(enabled)

    suspend fun setRecentsEnabled(enabled: Boolean) = managementService.setRecentsEnabled(enabled)
}

data class LocalNetworkEditorRequest(val generation: Long, val wanted: Boolean)

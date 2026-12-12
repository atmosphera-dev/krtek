package net.mullvad.mullvadvpn.feature.lansharing.impl

import arrow.core.Either
import java.io.InputStream
import java.util.UUID
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import net.mullvad.mullvadvpn.lib.model.HomeImportConfirmation
import net.mullvad.mullvadvpn.lib.model.HomeImportDraft
import net.mullvad.mullvadvpn.lib.model.HomeImportError
import net.mullvad.mullvadvpn.lib.model.HomeImportPreview
import net.mullvad.mullvadvpn.lib.model.HomeImportSource
import net.mullvad.mullvadvpn.lib.repository.SettingsRepository

/** Owns the preview handle from receipt until confirmation, dismissal or teardown. */
internal class HomeImportSettings(
    private val repository: SettingsRepository,
    private val scope: CoroutineScope,
    private val saving: MutableStateFlow<Boolean>,
    private val error: MutableStateFlow<Int?>,
    private val editor: MutableStateFlow<HomeTunnelEditor?>,
    private val changes: LocalPolicyChanges,
) {
    fun handle(action: HomeTunnelAction.Import) {
        when (action) {
            is HomeTunnelAction.PreviewText -> previewText(action.requestId, action.text)
            is HomeTunnelAction.PreviewDocument -> previewDocument(action.requestId, action.open)
            is HomeTunnelAction.PreviewManual -> previewManual(action.requestId, action.source)
            is HomeTunnelAction.ConfirmImport -> confirm(action.requestId)
            is HomeTunnelAction.CancelImport -> cancel(action.requestId)
        }
    }

    fun begin(mode: HomeImportMode) {
        editor.value = HomeTunnelEditor.Import(UUID.randomUUID(), mode)
        error.value = null
    }

    private fun previewText(requestId: UUID, source: String) =
        preview(requestId, setOf(HomeImportMode.Paste, HomeImportMode.Scan)) {
            repository.previewHomeImport(source)
        }

    private fun previewDocument(requestId: UUID, open: () -> InputStream?) =
        preview(requestId, setOf(HomeImportMode.Document)) { repository.previewHomeImport(open) }

    private fun previewManual(requestId: UUID, source: HomeImportSource.Manual) =
        preview(requestId, setOf(HomeImportMode.Manual)) { repository.previewHomeImport(source) }

    private fun preview(
        requestId: UUID,
        modes: Set<HomeImportMode>,
        request: suspend () -> Either<HomeImportError, HomeImportPreview>,
    ) {
        val input = currentImport(requestId) ?: return
        if (input.mode !in modes || input.preview != null || saving.value) return
        // Both completions descend from the same clean attempt, never the previous failure.
        val loading = input.copy(previewLoading = true, failure = null)
        editor.value = loading
        changes.save {
            // A request that already started can return a daemon-owned handle after dismissal or
            // teardown. Keep receiving until we can release it; never publish to a retired editor.
            withContext(NonCancellable) {
                request()
                    .fold(
                        { failure ->
                            if (acceptsPreview(requestId)) {
                                editor.value =
                                    loading.copy(previewLoading = false, failure = failure)
                            }
                        },
                        { preview ->
                            if (acceptsPreview(requestId)) {
                                editor.value =
                                    loading.copy(
                                        previewLoading = false,
                                        preview = preview,
                                        routedPrefixes = initialHomeRanges(preview),
                                    )
                            } else {
                                repository.cancelHomeImport(preview.draft)
                            }
                        },
                    )
            }
        }
    }

    private fun currentImport(requestId: UUID): HomeTunnelEditor.Import? =
        (editor.value as? HomeTunnelEditor.Import)?.takeIf { it.requestId == requestId }

    private fun acceptsPreview(requestId: UUID) = scope.isActive && currentImport(requestId) != null

    private fun confirm(requestId: UUID) {
        val current = currentImport(requestId)?.takeIf { it.canConfirm && !saving.value } ?: return
        val policy = repository.settingsUpdates.value?.localNetworkAccess ?: return
        val problem = homeRangeProblem(current.routedPrefixes, policy.rules.flatMap { it.cidrs })
        if (problem == null) {
            saveImport(current, checkNotNull(current.preview))
        } else {
            error.value = problem.message
        }
    }

    private fun saveImport(current: HomeTunnelEditor.Import, preview: HomeImportPreview) {
        val routes = current.routedPrefixes.takeUnless { it == preview.routedPrefixes }
        changes.save {
            repository
                .confirmHomeImport(HomeImportConfirmation(preview.draft, routes))
                .fold(
                    { failure -> editor.value = current.copy(failure = failure) },
                    { editor.value = null },
                )
        }
    }

    private fun cancel(requestId: UUID) {
        val current = currentImport(requestId) ?: return
        if (saving.value && !current.previewLoading) return
        clear()
    }

    fun clear() {
        val current = editor.value as? HomeTunnelEditor.Import ?: return
        val draft = current.preview?.draft
        editor.value = null
        draft?.let(::release)
    }

    private fun release(draft: HomeImportDraft) {
        // UNDISPATCHED enters the cleanup even if ViewModelScope was already cancelled.
        scope.launch(start = CoroutineStart.UNDISPATCHED) {
            withContext(NonCancellable) { repository.cancelHomeImport(draft) }
        }
    }

    fun updateRoutes(prefixes: List<String>) {
        val current = editor.value as? HomeTunnelEditor.Import ?: return
        if (!saving.value && current.preview != null) {
            editor.value = current.copy(routedPrefixes = prefixes.toList())
            error.value = null
        }
    }
}

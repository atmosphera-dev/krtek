package net.mullvad.mullvadvpn.feature.lansharing.impl

import arrow.core.Either
import java.util.UUID
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.Job
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import net.mullvad.mullvadvpn.lib.model.HomeImportConfirmation
import net.mullvad.mullvadvpn.lib.model.HomeImportDraft
import net.mullvad.mullvadvpn.lib.model.HomeImportError
import net.mullvad.mullvadvpn.lib.model.HomeImportPreview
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
    private var previewJob: Job? = null
    private var confirmation: PendingConfirmation? = null

    private data class PendingConfirmation(val draft: HomeImportDraft, val job: Job)

    fun handle(action: HomeTunnelAction.Import) {
        when (action) {
            is HomeTunnelAction.PreviewText ->
                preview(action.requestId, setOf(HomeImportMode.Paste, HomeImportMode.Scan)) {
                    repository.previewHomeImport(action.text)
                }
            is HomeTunnelAction.PreviewDocument ->
                preview(action.requestId, setOf(HomeImportMode.Document)) {
                    repository.previewHomeImport(action.open)
                }
            is HomeTunnelAction.PreviewManual ->
                preview(action.requestId, setOf(HomeImportMode.Manual)) {
                    repository.previewHomeImport(action.source)
                }
            is HomeTunnelAction.ConfirmImport -> confirm(action.requestId)
            is HomeTunnelAction.CancelImport -> cancel(action.requestId)
        }
    }

    fun begin(mode: HomeImportMode) {
        editor.value = HomeTunnelEditor.Import(UUID.randomUUID(), mode)
        error.value = null
    }

    private fun preview(
        requestId: UUID,
        modes: Set<HomeImportMode>,
        request: suspend () -> Either<HomeImportError, HomeImportPreview>,
    ) {
        val input = currentImport(requestId) ?: return
        if (input.mode !in modes || input.preview != null || input.previewLoading || saving.value) {
            return
        }
        // Both completions descend from the same clean attempt, never the previous failure.
        val loading = input.copy(previewLoading = true, failure = null)
        editor.value = loading
        // Install ownership before starting, including with an immediate dispatcher.
        previewJob =
            scope.launch(start = CoroutineStart.LAZY) {
                val job = checkNotNull(currentCoroutineContext()[Job])
                try {
                    val result = request()
                    // No suspension between receipt and the publish-or-release decision.
                    receivePreview(loading, result, job)
                } finally {
                    finishPreview(requestId, job)
                }
            }
        previewJob?.start()
    }

    private fun receivePreview(
        loading: HomeTunnelEditor.Import,
        result: Either<HomeImportError, HomeImportPreview>,
        job: Job,
    ) {
        val accepts = job.isActive && acceptsPreview(loading.requestId)
        result.fold(
            { failure ->
                if (accepts) editor.value = loading.copy(previewLoading = false, failure = failure)
            },
            { preview ->
                if (accepts) {
                    editor.value =
                        loading.copy(
                            previewLoading = false,
                            preview = preview,
                            routedPrefixes = initialHomeRanges(preview),
                        )
                } else {
                    release(preview.draft)
                }
            },
        )
    }

    private fun finishPreview(requestId: UUID, job: Job) {
        if (previewJob !== job) return
        previewJob = null
        currentImport(requestId)?.let { editor.value = it.copy(previewLoading = false) }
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
        val job =
            changes.save {
                repository
                    .confirmHomeImport(HomeImportConfirmation(preview.draft, routes))
                    .fold(
                        { failure ->
                            if (currentImport(current.requestId) != null) {
                                editor.value = current.copy(failure = failure)
                            }
                        },
                        { if (currentImport(current.requestId) != null) editor.value = null },
                    )
            } ?: return
        confirmation = PendingConfirmation(preview.draft, job)
    }

    private fun cancel(requestId: UUID) {
        val current = currentImport(requestId) ?: return
        if (saving.value && !current.previewLoading) return
        clear()
    }

    fun clear() {
        val pending = previewJob
        previewJob = null
        pending?.cancel()
        val current = editor.value as? HomeTunnelEditor.Import ?: return
        val draft = current.preview?.draft
        editor.value = null
        draft?.let(::release)
    }

    private fun release(draft: HomeImportDraft) {
        val pending = confirmation?.takeIf { it.draft == draft }
        if (pending != null) confirmation = null
        // UNDISPATCHED enters the cleanup even if ViewModelScope was already cancelled.
        scope.launch(start = CoroutineStart.UNDISPATCHED) {
            withContext(NonCancellable) {
                // Cancellation must not race the daemon's consumption of a confirmed draft.
                pending?.job?.join()
                repository.cancelHomeImport(draft)
            }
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

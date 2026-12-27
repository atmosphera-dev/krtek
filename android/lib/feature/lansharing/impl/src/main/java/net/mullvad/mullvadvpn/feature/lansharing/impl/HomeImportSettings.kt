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
import net.mullvad.mullvadvpn.lib.model.SplitDnsPolicy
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
    private val scan =
        HomeImportScan(editor) { input, text ->
            preview(input.requestId, HomeImportMode.Scan) { repository.previewHomeImport(text) }
        }

    private data class PendingConfirmation(val draft: HomeImportDraft, val job: Job)

    fun handle(action: HomeTunnelAction.Import) {
        when (action) {
            is HomeTunnelAction.PreviewText ->
                preview(action.requestId, HomeImportMode.Paste) {
                    repository.previewHomeImport(action.text)
                }
            is HomeTunnelAction.ScannedCode ->
                currentImport(action.requestId)
                    ?.takeUnless { saving.value }
                    ?.let { scan.read(it, action.text) }
            is HomeTunnelAction.PreviewDocument ->
                preview(action.requestId, HomeImportMode.Document) {
                    repository.previewHomeImport(action.open)
                }
            is HomeTunnelAction.PreviewManual ->
                preview(action.requestId, HomeImportMode.Manual) {
                    repository.previewHomeImport(action.source)
                }
            is HomeTunnelAction.ConfirmImport -> confirm(action.requestId)
            is HomeTunnelAction.CancelImport -> cancel(action.requestId)
            is HomeTunnelAction.UseSplitDns -> useSplitDns(action)
            is HomeTunnelAction.EditSplitDns -> editSplitDns(action)
        }
    }

    fun begin(mode: HomeImportMode) {
        scan.clear()
        editor.value = HomeTunnelEditor.Import(UUID.randomUUID(), mode)
        error.value = null
    }

    private fun preview(
        requestId: UUID,
        mode: HomeImportMode,
        request: suspend () -> Either<HomeImportError, HomeImportPreview>,
    ) {
        val input = currentImport(requestId) ?: return
        if (input.mode != mode || input.preview != null || input.previewLoading || saving.value) {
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
        val accepts = job.isActive && scope.isActive && currentImport(loading.requestId) != null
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

    private fun useSplitDns(action: HomeTunnelAction.UseSplitDns) {
        val policy =
            repository.settingsUpdates.value?.localNetworkAccess?.takeIf {
                it.supportsSplitDnsPathModes && !saving.value
            } ?: return
        val current = currentImport(action.requestId)?.takeIf { it.preview != null } ?: return
        val preview = checkNotNull(current.preview)
        val draft =
            current.splitDns
                ?: if (action.enabled) {
                    initialSplitDnsDraft(policy, SplitDnsTunnel.from(preview))
                        .copy(domains = policy.splitDns.suffixes.map(SplitDnsDomainDraft::from))
                } else null
        editor.value = current.copy(useSplitDns = action.enabled, splitDns = draft)
        error.value = null
    }

    private fun editSplitDns(action: HomeTunnelAction.EditSplitDns) {
        val current =
            currentImport(action.requestId)?.takeIf { it.useSplitDns && !saving.value } ?: return
        val draft = current.splitDns ?: return
        editor.value = current.copy(splitDns = action.update(draft))
        error.value = null
    }

    private fun confirm(requestId: UUID) {
        val current = currentImport(requestId)?.takeIf { it.canConfirm && !saving.value } ?: return
        val policy = repository.settingsUpdates.value?.localNetworkAccess ?: return
        val preview = checkNotNull(current.preview)
        val rangeProblem =
            homeRangeProblem(current.routedPrefixes, policy.rules.flatMap { it.cidrs })
        val splitDns =
            current.splitDns?.inlinePolicy(policy.rules, SplitDnsTunnel.from(preview)).takeIf {
                current.useSplitDns && policy.supportsSplitDnsPathModes
            }
        when {
            rangeProblem != null -> error.value = rangeProblem.message
            current.useSplitDns && splitDns == null -> error.value = R.string.split_dns_invalid
            else -> saveImport(current, preview, splitDns)
        }
    }

    private fun saveImport(
        current: HomeTunnelEditor.Import,
        preview: HomeImportPreview,
        splitDns: SplitDnsPolicy?,
    ) {
        val routes = current.routedPrefixes.takeUnless { it == preview.routedPrefixes }
        val job =
            changes.save {
                repository
                    .confirmHomeImport(HomeImportConfirmation(preview.draft, routes, splitDns))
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
        scan.clear()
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

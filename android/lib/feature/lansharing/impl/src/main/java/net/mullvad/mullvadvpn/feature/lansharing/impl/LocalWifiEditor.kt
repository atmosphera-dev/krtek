package net.mullvad.mullvadvpn.feature.lansharing.impl

import kotlin.time.Duration.Companion.seconds
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.collect
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.launch
import net.mullvad.mullvadvpn.lib.model.ConnectedWifi
import net.mullvad.mullvadvpn.lib.model.LocalNetworkAccess
import net.mullvad.mullvadvpn.lib.model.WifiUnknownReason
import net.mullvad.mullvadvpn.lib.repository.SettingsRepository

/** Owns the connected Wi-Fi request and applies its answer only to the requesting rule draft. */
internal class LocalWifiEditor(
    private val repository: SettingsRepository,
    private val scope: CoroutineScope,
    private val editor: StateFlow<LocalEditorState>,
    private val setEditor: (LocalEditorState) -> Unit,
    private val requestPermission: suspend () -> Unit,
) {
    private var wifiRequests = 0L

    init {
        scope.launch {
            editor
                .map { it.draft != null }
                .distinctUntilChanged()
                .collectLatest { open -> if (open) repository.observeLocalNetworkForEditor() }
        }
        scope.launch {
            // Closing, replacing or editing the draft, or receiving an answer, cancels the
            // deadline. Expiry only explains the delay; a fresh answer can still fill the draft.
            editor
                .map { if (it.waitingForWifi) it.wifiRequest else null }
                .distinctUntilChanged()
                .collectLatest { request ->
                    if (request != null) {
                        delay(WIFI_ANSWER_DEADLINE)
                        val edit = editor.value
                        val wifi = repository.localNetworkStatus.value?.currentWifi
                        val pending =
                            wifi == null ||
                                (wifi as? ConnectedWifi.Unknown)?.reason ==
                                    WifiUnknownReason.Pending
                        if (edit.waitingForWifi && edit.wifiRequest == request && pending) {
                            setEditor(
                                edit.copy(wifiMessage = R.string.local_access_wifi_not_available)
                            )
                        }
                    }
                }
        }
        scope.launch {
            combine(repository.localNetworkStatus, editor) { status, edit ->
                    status?.currentWifi to edit.waitingForWifi
                }
                .collect { (wifi, waiting) ->
                    val edit = editor.value
                    if (!waiting || !edit.waitingForWifi || edit.draft == null) return@collect
                    when {
                        wifi is ConnectedWifi.Known -> fillConnectedWifi(wifi)
                        wifi is ConnectedWifi.Unknown && !wifi.reason.awaitsWifi() ->
                            setEditor(
                                edit.copy(
                                    waitingForWifi = false,
                                    wifiMessage = wifi.reason.message(),
                                )
                            )
                    }
                }
        }
    }

    fun useConnectedWifi() {
        val wifi = repository.localNetworkStatus.value?.currentWifi
        if (wifi is ConnectedWifi.Known) fillConnectedWifi(wifi)
        else {
            val edit = editor.value
            val draft = edit.draft ?: return
            val reason = (wifi as? ConnectedWifi.Unknown)?.reason ?: WifiUnknownReason.Pending
            setEditor(
                edit.copy(
                    draft =
                        if (draft.wifiNames.isEmpty())
                            draft.copy(wifiNames = listOf(LocalWifiDraft("")))
                        else draft,
                    waitingForWifi = reason.awaitsWifi(),
                    wifiMessage = reason.message(),
                    wifiRequest = ++wifiRequests,
                )
            )
            if (reason == WifiUnknownReason.PermissionMissing) scope.launch { requestPermission() }
        }
    }

    private fun fillConnectedWifi(wifi: ConnectedWifi.Known) {
        val edit = editor.value
        val draft = edit.draft ?: return
        val names = draft.wifiNames.toMutableList()
        val blank = names.indexOfFirst { it.text.isEmpty() }
        when {
            names.any { it.identity() == wifi.ssid } -> Unit
            blank >= 0 -> names[blank] = LocalWifiDraft.from(wifi.ssid)
            names.size < LocalNetworkAccess.MAX_SSIDS_PER_RULE ->
                names.add(LocalWifiDraft.from(wifi.ssid))
            else -> {
                setEditor(
                    edit.copy(
                        waitingForWifi = false,
                        wifiMessage = R.string.local_access_wifi_limit,
                    )
                )
                return
            }
        }
        setEditor(
            edit.copy(
                draft = draft.copy(wifiNames = names),
                waitingForWifi = false,
                wifiMessage = null,
            )
        )
    }
}

/** Allow for a slow binder response before telling the user that the name can be typed in. */
private val WIFI_ANSWER_DEADLINE = 5.seconds

/** Observation has not answered yet, or awaits access that the user is being asked for. */
private fun WifiUnknownReason.awaitsWifi() =
    this == WifiUnknownReason.Pending || this == WifiUnknownReason.PermissionMissing

internal fun WifiUnknownReason.message(): Int =
    when (this) {
        WifiUnknownReason.PermissionMissing -> R.string.local_access_fine_missing
        WifiUnknownReason.LocationOff -> R.string.local_access_wifi_location_off
        WifiUnknownReason.NotOnWifi -> R.string.local_access_not_on_wifi
        WifiUnknownReason.MultipleWifi -> R.string.local_access_multiple_wifi
        WifiUnknownReason.Pending -> R.string.local_access_waiting_wifi
    }

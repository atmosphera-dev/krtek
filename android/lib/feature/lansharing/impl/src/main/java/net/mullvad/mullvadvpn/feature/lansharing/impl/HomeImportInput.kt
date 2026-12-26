package net.mullvad.mullvadvpn.feature.lansharing.impl

import android.content.ActivityNotFoundException
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextField
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation
import net.mullvad.mullvadvpn.lib.common.compose.SecureScreenWhileInView
import net.mullvad.mullvadvpn.lib.common.compose.accessibilityDataSensitive
import net.mullvad.mullvadvpn.lib.model.HomeImportError
import net.mullvad.mullvadvpn.lib.model.HomeImportSource
import net.mullvad.mullvadvpn.lib.model.MAX_HOME_IMPORT_BYTES
import net.mullvad.mullvadvpn.lib.ui.component.text.ScreenDescription
import net.mullvad.mullvadvpn.lib.ui.component.textfield.CustomTextField
import net.mullvad.mullvadvpn.lib.ui.component.textfield.mullvadDarkTextFieldColors

@Composable
internal fun HomeImportInput(
    editor: HomeTunnelEditor.Import,
    onAction: (HomeTunnelAction) -> Unit,
    onClose: () -> Unit,
    modifier: Modifier,
) {
    when (editor.mode) {
        HomeImportMode.Paste -> HomePasteInput(editor, onAction, onClose, modifier)
        HomeImportMode.Manual -> HomeManualInput(editor, onAction, onClose, modifier)
        HomeImportMode.Document -> HomeDocumentInput(editor, onAction, onClose, modifier)
        HomeImportMode.Scan -> HomeScanInput(editor, onAction, onClose, modifier)
    }
}

@Composable
private fun HomePasteInput(
    editor: HomeTunnelEditor.Import,
    onAction: (HomeTunnelAction) -> Unit,
    onClose: () -> Unit,
    modifier: Modifier,
) {
    SecureScreenWhileInView()
    val focus = LocalFocusManager.current
    var config by remember { mutableStateOf("") }
    HomeEditorLayout(
        modifier,
        R.string.home_tunnel_paste,
        R.string.home_tunnel_review_action,
        editor.failure?.text(),
        config.isNotBlank() && !editor.previewLoading,
        true,
        onSave = {
            focus.clearFocus()
            onAction(HomeTunnelAction.PreviewText(editor.requestId, config))
        },
        onCancel = onClose,
    ) {
        TextField(
            modifier = Modifier.fillMaxWidth().accessibilityDataSensitive(),
            value = config,
            onValueChange = { if (it.length <= MAX_HOME_IMPORT_BYTES) config = it },
            label = { Text(stringResource(R.string.home_tunnel_config)) },
            enabled = !editor.previewLoading,
            colors = mullvadDarkTextFieldColors(),
            keyboardOptions =
                KeyboardOptions(autoCorrectEnabled = false, keyboardType = KeyboardType.Password),
        )
        if (editor.previewLoading) {
            ScreenDescription(
                stringResource(R.string.home_tunnel_reading),
                style = MaterialTheme.typography.bodyMedium,
            )
        }
    }
}

@Composable
private fun HomeManualInput(
    editor: HomeTunnelEditor.Import,
    onAction: (HomeTunnelAction) -> Unit,
    onClose: () -> Unit,
    modifier: Modifier,
) {
    SecureScreenWhileInView()
    val focus = LocalFocusManager.current
    val values = remember { mutableStateMapOf<ManualField, String>() }
    HomeEditorLayout(
        modifier,
        R.string.home_tunnel_manual,
        R.string.home_tunnel_review_action,
        editor.failure?.text(),
        !editor.previewLoading &&
            ManualField.entries.all {
                !it.required || !values[it].isNullOrBlank()
            },
        true,
        onSave = {
            focus.clearFocus()
            onAction(HomeTunnelAction.PreviewManual(editor.requestId, values.manualSource()))
        },
        onCancel = onClose,
    ) {
        ManualField.entries.forEach { field ->
            CustomTextField(
                value = values[field].orEmpty(),
                labelText = stringResource(field.label),
                modifier = if (field.secret) Modifier.accessibilityDataSensitive() else Modifier,
                keyboardType = if (field.secret) KeyboardType.Password else KeyboardType.Uri,
                onValueChanged = { values[field] = it },
                onSubmit = {},
                isEnabled = !editor.previewLoading,
                isValidValue = true,
                isDigitsOnlyAllowed = false,
                maxCharLength = MAX_HOME_IMPORT_BYTES,
                visualTransformation =
                    if (field.secret) PasswordVisualTransformation() else VisualTransformation.None,
            )
        }
        if (editor.previewLoading) {
            ScreenDescription(
                stringResource(R.string.home_tunnel_reading),
                style = MaterialTheme.typography.bodyMedium,
            )
        }
    }
}

private enum class ManualField(
    val label: Int,
    val required: Boolean = false,
    val secret: Boolean = false,
) {
    PrivateKey(R.string.home_tunnel_private_key, required = true, secret = true),
    Addresses(R.string.home_tunnel_addresses, required = true),
    Dns(R.string.home_tunnel_manual_dns),
    Mtu(R.string.home_tunnel_manual_mtu),
    PublicKey(R.string.home_tunnel_public_key, required = true),
    PresharedKey(R.string.home_tunnel_preshared_key, secret = true),
    AllowedIps(R.string.home_tunnel_allowed_ips, required = true),
    Endpoint(R.string.home_tunnel_endpoint, required = true),
    Keepalive(R.string.home_tunnel_keepalive),
}

private fun Map<ManualField, String>.manualSource(): HomeImportSource.Manual {
    fun value(field: ManualField) = get(field).orEmpty()
    return HomeImportSource.Manual(
        HomeImportSource.Manual.Local(
            value(ManualField.PrivateKey),
            value(ManualField.Addresses),
            value(ManualField.Dns),
            value(ManualField.Mtu),
        ),
        HomeImportSource.Manual.Peer(
            value(ManualField.PublicKey),
            value(ManualField.AllowedIps),
            value(ManualField.Endpoint),
            value(ManualField.PresharedKey),
            value(ManualField.Keepalive),
        ),
    )
}

@Composable
private fun HomeDocumentInput(
    editor: HomeTunnelEditor.Import,
    onAction: (HomeTunnelAction) -> Unit,
    onClose: () -> Unit,
    modifier: Modifier,
) {
    val resolver = LocalContext.current.contentResolver
    val picker =
        rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
            if (uri == null) onClose()
            else
                onAction(
                    HomeTunnelAction.PreviewDocument(editor.requestId) {
                        resolver.openInputStream(uri)
                    }
                )
        }
    // Providers may advertise .conf as text or as a generic binary document. The bounded
    // repository reader and WireGuard parser validate the actual stream, not the MIME label.
    val launch = {
        try {
            picker.launch(arrayOf("*/*"))
        } catch (_: ActivityNotFoundException) {
            onAction(HomeTunnelAction.PreviewDocument(editor.requestId) { null })
        }
    }
    var launched by rememberSaveable { mutableStateOf(false) }
    LaunchedEffect(Unit) {
        if (!launched && !editor.previewLoading && editor.failure == null) {
            launched = true
            launch()
        }
    }
    HomeEditorLayout(
        modifier,
        R.string.home_tunnel_document,
        R.string.try_again,
        editor.failure?.text(),
        editor.failure != null && !editor.previewLoading,
        true,
        onSave = launch,
        onCancel = onClose,
    ) {
        if (editor.previewLoading) {
            ScreenDescription(
                stringResource(R.string.home_tunnel_reading),
                style = MaterialTheme.typography.bodyMedium,
            )
        }
    }
}

@Composable
internal fun HomeImportError.text(): String =
    if (this is HomeImportError.InvalidSetting) stringResource(message(), name)
    else stringResource(message())

internal fun HomeImportError.message(): Int =
    when (this) {
        HomeImportError.InvalidInput -> R.string.home_tunnel_invalid_config
        is HomeImportError.InvalidSetting -> R.string.home_tunnel_invalid_setting
        HomeImportError.InputTooLarge -> R.string.home_tunnel_config_too_large
        HomeImportError.DocumentUnreadable -> R.string.home_tunnel_document_unreadable
        HomeImportError.LinkDamaged -> R.string.home_tunnel_link_damaged
        HomeImportError.LinkFormatTooNew -> R.string.home_tunnel_link_too_new
        HomeImportError.SubscriptionLink -> R.string.home_tunnel_link_subscription
        HomeImportError.AdminLink -> R.string.home_tunnel_link_admin
        HomeImportError.UnsupportedProtocol -> R.string.home_tunnel_link_protocol
        HomeImportError.SeveralConnections -> R.string.home_tunnel_link_several
        HomeImportError.NoClientConfiguration -> R.string.home_tunnel_link_incomplete
        HomeImportError.PreviewExpired -> R.string.home_tunnel_preview_expired
        HomeImportError.PolicyChanged -> R.string.local_access_conflict
        HomeImportError.Unavailable,
        HomeImportError.Unexpected -> R.string.home_tunnel_import_unavailable
    }

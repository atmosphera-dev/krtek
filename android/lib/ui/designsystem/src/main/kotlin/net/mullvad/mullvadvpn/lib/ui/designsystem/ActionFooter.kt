package net.mullvad.mullvadvpn.lib.ui.designsystem

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.unit.dp
import net.mullvad.mullvadvpn.lib.ui.resource.R
import net.mullvad.mullvadvpn.lib.ui.theme.Dimens
import net.mullvad.mullvadvpn.lib.ui.theme.color.positive

@Composable
fun ActionFooter(
    confirmText: String,
    canConfirm: Boolean,
    busy: Boolean,
    onCancel: () -> Unit,
    onConfirm: () -> Unit,
    modifier: Modifier = Modifier,
    destructive: Boolean = false,
    cancelText: String = stringResource(R.string.cancel),
    error: String? = null,
    cancelModifier: Modifier = Modifier,
    confirmModifier: Modifier = Modifier,
) {
    val colors = MaterialTheme.colorScheme
    Column(
        modifier
            .fillMaxWidth()
            .background(colors.background)
            .navigationBarsPadding()
            .imePadding()
            .padding(horizontal = Dimens.sideMarginNew)
    ) {
        HorizontalDivider(thickness = Dimens.thinBorderWidth, color = colors.outlineVariant)
        Spacer(Modifier.height(12.dp))
        if (error != null) {
            Text(
                text = error,
                modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite },
                style = MaterialTheme.typography.bodyMedium,
                color = colors.error,
            )
            Spacer(Modifier.height(8.dp))
        }
        ActionButtonPair(
            confirmText = confirmText,
            cancelText = cancelText,
            canConfirm = canConfirm,
            busy = busy,
            destructive = destructive,
            onCancel = onCancel,
            onConfirm = onConfirm,
            cancelModifier = cancelModifier,
            confirmModifier = confirmModifier,
        )
        Spacer(Modifier.height(12.dp))
    }
}

@Composable
fun ActionButtonPair(
    confirmText: String,
    cancelText: String,
    onCancel: () -> Unit,
    onConfirm: () -> Unit,
    modifier: Modifier = Modifier,
    canConfirm: Boolean = true,
    busy: Boolean = false,
    destructive: Boolean = false,
    cancelModifier: Modifier = Modifier,
    confirmModifier: Modifier = Modifier,
) {
    val colors = MaterialTheme.colorScheme
    val actionColors =
        ButtonDefaults.buttonColors(
            containerColor = if (destructive) colors.error else colors.positive,
            contentColor = colors.background,
            disabledContainerColor = colors.outlineVariant,
            disabledContentColor = colors.onSurfaceVariant,
        )
    val padding = PaddingValues(horizontal = 8.dp, vertical = 8.dp)
    Row(
        modifier = modifier.fillMaxWidth().height(IntrinsicSize.Min).heightIn(min = 48.dp),
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        ColoredOutlinedButton(
            text = AnnotatedString(cancelText),
            outlineColor = if (busy) colors.outlineVariant else colors.outline,
            textColor = colors.onSurface,
            onClick = onCancel,
            modifier = cancelModifier.weight(1f).fillMaxHeight(),
            isEnabled = !busy,
            disabledTextColor = colors.onSurfaceVariant,
            disabledContainerColor = colors.outlineVariant,
            contentPadding = padding,
            fillHeight = true,
        )
        val actionModifier = confirmModifier.weight(1f).fillMaxHeight()
        if (destructive) {
            NegativeButton(
                text = confirmText,
                onClick = onConfirm,
                modifier = actionModifier,
                colors = actionColors,
                isEnabled = canConfirm && !busy,
                isLoading = busy,
                contentPadding = padding,
                fillHeight = true,
            )
        } else {
            PrimaryButton(
                text = confirmText,
                onClick = onConfirm,
                modifier = actionModifier,
                colors = actionColors,
                isEnabled = canConfirm && !busy,
                isLoading = busy,
                contentPadding = padding,
                fillHeight = true,
            )
        }
    }
}

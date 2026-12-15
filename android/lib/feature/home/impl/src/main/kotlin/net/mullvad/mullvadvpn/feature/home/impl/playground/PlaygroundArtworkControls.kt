package net.mullvad.mullvadvpn.feature.home.impl.playground

import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import net.mullvad.mullvadvpn.feature.home.impl.connect.MascotArtwork
import net.mullvad.mullvadvpn.lib.ui.designsystem.SectionHeading
import net.mullvad.mullvadvpn.lib.ui.resource.R
import net.mullvad.mullvadvpn.lib.ui.theme.Dimens

@Composable
internal fun rememberArtworkPicker(viewModel: PlaygroundViewModel): (ArtworkSlot) -> Unit {
    val resolver = LocalContext.current.contentResolver
    var requestedSlot by rememberSaveable { mutableStateOf<ArtworkSlot?>(null) }
    val picker =
        rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
            val slot = requestedSlot
            requestedSlot = null
            if (uri != null && slot != null) viewModel.loadArtwork(slot, resolver, uri)
        }
    return { slot ->
        requestedSlot = slot
        picker.launch(arrayOf(PngMimeType))
    }
}

@Composable
internal fun ArtworkControls(
    artwork: MascotArtwork<ImageBitmap>,
    error: ArtworkSlot?,
    onLoad: (ArtworkSlot) -> Unit,
    onReset: (ArtworkSlot) -> Unit,
) {
    Column(verticalArrangement = Arrangement.spacedBy(Dimens.smallPadding)) {
        SectionHeading(
            stringResource(R.string.playground_artwork),
            style = MaterialTheme.typography.titleMedium,
            inset = 0.dp,
            color = LocalContentColor.current,
            announceHeading = false,
        )
        ArtworkSlot.entries.forEach { slot ->
            Column {
                PlaygroundLabel(stringResource(slot.label))
                FlowRow(horizontalArrangement = Arrangement.spacedBy(Dimens.smallPadding)) {
                    OutlinedButton(onClick = { onLoad(slot) }) {
                        PlaygroundLabel(stringResource(R.string.playground_load_png))
                    }
                    TextButton(
                        enabled = artwork.resolve(slot.drawable) != null,
                        onClick = { onReset(slot) },
                    ) {
                        PlaygroundLabel(stringResource(R.string.playground_reset))
                    }
                }
                if (error == slot) {
                    Text(
                        stringResource(R.string.playground_png_error),
                        color = MaterialTheme.colorScheme.error,
                    )
                }
            }
        }
    }
}

package net.mullvad.mullvadvpn.feature.lansharing.impl

import android.os.Parcelable
import androidx.annotation.StringRes
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.relocation.BringIntoViewRequester
import androidx.compose.foundation.relocation.bringIntoViewRequester
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.listSaver
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import java.util.UUID
import kotlinx.parcelize.Parcelize
import net.mullvad.mullvadvpn.lib.ui.designsystem.PrimaryTextButton
import net.mullvad.mullvadvpn.lib.ui.theme.Dimens
import net.mullvad.mullvadvpn.lib.ui.theme.color.positive
import net.mullvad.mullvadvpn.lib.ui.theme.shape.GroupShape

@Parcelize
internal data class RepeatedFieldRow(val id: String, val text: String) : Parcelable {
    companion object {
        fun create(text: String) = RepeatedFieldRow(UUID.randomUUID().toString(), text)
    }
}

internal data class RepeatedFieldLabels(
    @StringRes val label: Int,
    @StringRes val placeholder: Int,
    @StringRes val add: Int,
    @StringRes val remove: Int,
    val fieldTag: (Int) -> String,
    val addTag: String,
    val removeTag: (Int) -> String,
)

@Composable
internal fun RepeatedFields(
    rows: List<RepeatedFieldRow>,
    labels: RepeatedFieldLabels,
    enabled: Boolean,
    onUpdate: (List<RepeatedFieldRow>) -> Unit,
    rowError: (RepeatedFieldRow) -> Int? = { null },
    rowSupportingText: @Composable (RepeatedFieldRow) -> Unit = {},
    splitInput: (String) -> List<String> = ::listOf,
) {
    val placeholder = remember { RepeatedFieldRow.create("") }
    val displayed = rows.ifEmpty { listOf(placeholder) }
    var focusRow by remember { mutableStateOf<String?>(null) }
    Column(verticalArrangement = Arrangement.spacedBy(Dimens.smallPadding)) {
        displayed.forEachIndexed { index, row ->
            key(row.id) {
                val focus = remember { FocusRequester() }
                val placement = remember { BringIntoViewRequester() }
                Column {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        PolicyTextField(
                            text = row.text,
                            label = labels.label,
                            placeholder = labels.placeholder,
                            modifier =
                                Modifier.weight(1f)
                                    .focusRequester(focus)
                                    .bringIntoViewRequester(placement)
                                    .testTag(labels.fieldTag(index)),
                            enabled = enabled,
                            error = rowError(row),
                            onChange = { value ->
                                onUpdate(replaceRepeatedField(displayed, index, splitInput(value)))
                            },
                        )
                        if (row.text.isNotEmpty() || displayed.size > 1) {
                            IconButton(
                                enabled = enabled,
                                modifier = Modifier.size(48.dp).testTag(labels.removeTag(index)),
                                onClick = { onUpdate(rows.filterNot { it.id == row.id }) },
                            ) {
                                Icon(Icons.Rounded.Close, stringResource(labels.remove, index + 1))
                            }
                        }
                    }
                    rowSupportingText(row)
                }
                LaunchedEffect(focusRow, enabled) {
                    if (focusRow == row.id && enabled) {
                        focus.requestFocus()
                        placement.bringIntoView()
                        focusRow = null
                    }
                }
            }
        }
        if (displayed.all { it.text.isNotEmpty() && rowError(it) == null }) {
            PrimaryTextButton(
                modifier = Modifier.testTag(labels.addTag),
                leadingIcon = { Icon(Icons.Rounded.Add, contentDescription = null) },
                text = stringResource(labels.add),
                isEnabled = enabled,
                onClick = {
                    val blank = RepeatedFieldRow.create("")
                    focusRow = blank.id
                    onUpdate(rows + blank)
                },
            )
        }
    }
}

internal fun replaceRepeatedField(
    rows: List<RepeatedFieldRow>,
    index: Int,
    values: List<String>,
): List<RepeatedFieldRow> =
    rows.take(index) +
        rows[index].copy(text = values.first()) +
        values.drop(1).map(RepeatedFieldRow::create) +
        rows.drop(index + 1)

@Composable
internal fun PolicyTextField(
    text: String,
    @StringRes label: Int,
    @StringRes placeholder: Int?,
    enabled: Boolean,
    onChange: (String) -> Unit,
    modifier: Modifier = Modifier,
    @StringRes error: Int? = null,
    keyboardType: KeyboardType = KeyboardType.Uri,
    reservesErrorLine: Boolean = false,
) {
    val colors = MaterialTheme.colorScheme
    val accent = colors.positive
    OutlinedTextField(
        value = text,
        onValueChange = onChange,
        modifier = modifier.fillMaxWidth().heightIn(min = 56.dp),
        label = { Text(stringResource(label), maxLines = 1, overflow = TextOverflow.Ellipsis) },
        placeholder = placeholder?.let { { Text(stringResource(it)) } },
        enabled = enabled,
        isError = error != null,
        supportingText =
            if (error == null && !reservesErrorLine) null
            else ({ Text(error?.let { stringResource(it) }.orEmpty()) }),
        keyboardOptions = KeyboardOptions(keyboardType = keyboardType, autoCorrectEnabled = false),
        singleLine = true,
        textStyle = MaterialTheme.typography.bodyLarge,
        shape = GroupShape,
        colors =
            OutlinedTextFieldDefaults.colors(
                focusedContainerColor = colors.surfaceContainer,
                unfocusedContainerColor = colors.surfaceContainer,
                errorContainerColor = colors.surfaceContainer,
                disabledContainerColor = colors.surfaceContainer,
                focusedBorderColor = accent,
                focusedLabelColor = accent,
                unfocusedBorderColor = colors.outlineVariant,
                cursorColor = accent,
            ),
    )
}

/** An editor owns these row identities for its lifetime, including while values are saved. */
@Composable
internal fun RepeatedTextFields(
    values: List<String>,
    labels: RepeatedFieldLabels,
    enabled: Boolean,
    onUpdate: (List<String>) -> Unit,
    rowError: (RepeatedFieldRow) -> Int? = { null },
    rowSupportingText: @Composable (RepeatedFieldRow) -> Unit = {},
    splitInput: (String) -> List<String> = ::listOf,
) {
    var rows by
        rememberSaveable(stateSaver = repeatedRowsSaver) {
            mutableStateOf(values.map(RepeatedFieldRow::create))
        }
    RepeatedFields(
        rows,
        labels,
        enabled,
        onUpdate = { next ->
            rows = next
            onUpdate(next.map { it.text }.filter(String::isNotEmpty))
        },
        rowError = rowError,
        rowSupportingText = rowSupportingText,
        splitInput = splitInput,
    )
}

private val repeatedRowsSaver =
    listSaver<List<RepeatedFieldRow>, RepeatedFieldRow>(save = { it }, restore = { it })

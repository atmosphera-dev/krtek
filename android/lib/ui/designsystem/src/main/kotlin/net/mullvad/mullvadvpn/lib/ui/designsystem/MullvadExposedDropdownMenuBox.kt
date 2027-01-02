package net.mullvad.mullvadvpn.lib.ui.designsystem

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.focusable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Check
import androidx.compose.material.icons.rounded.ExpandLess
import androidx.compose.material.icons.rounded.ExpandMore
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ExposedDropdownMenuAnchorType
import androidx.compose.material3.ExposedDropdownMenuBox
import androidx.compose.material3.ExposedDropdownMenuDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextField
import androidx.compose.material3.TextFieldColors
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.input.InputMode
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.platform.LocalInputModeManager
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntRect
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Popup
import androidx.compose.ui.window.PopupPositionProvider
import androidx.compose.ui.window.PopupProperties
import net.mullvad.mullvadvpn.lib.ui.resource.R
import net.mullvad.mullvadvpn.lib.ui.theme.Dimens
import net.mullvad.mullvadvpn.lib.ui.theme.color.PaletteTokens
import net.mullvad.mullvadvpn.lib.ui.theme.color.menuItemColors
import net.mullvad.mullvadvpn.lib.ui.theme.color.positive
import net.mullvad.mullvadvpn.lib.ui.theme.shape.GroupShape

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun MullvadExposedDropdownMenuBox(
    options: List<DropdownOption>,
    selectedId: String?,
    onSelect: (String) -> Unit,
    modifier: Modifier = Modifier,
    label: String? = null,
    enabled: Boolean = true,
    placeholder: String = "",
) {
    val selected = options.firstOrNull { it.id == selectedId }
    val fixedSelection = selected != null && options.size == 1
    val canOpen = canOpenDropdown(enabled && !fixedSelection, options.any { it.enabled })
    var requested by remember(canOpen, selectedId, options.map { it.id }) { mutableStateOf(false) }
    val expanded = canOpen && requested
    val focus = remember { FocusRequester() }
    val dismiss = {
        requested = false
        focus.requestFocus()
        Unit
    }
    ExposedDropdownMenuBox(
        expanded = expanded,
        onExpandedChange = { requested = canOpen && it },
        modifier = modifier,
    ) {
        val menuState =
            stringResource(
                if (expanded) R.string.dropdown_expanded else R.string.dropdown_collapsed
            )
        DropdownAnchor(
            label = label,
            value = selected?.title ?: placeholder,
            canOpen = canOpen,
            expanded = expanded,
            modifier =
                if (canOpen) {
                    Modifier.focusRequester(focus)
                        .menuAnchor(ExposedDropdownMenuAnchorType.PrimaryNotEditable)
                        .focusable()
                        .semantics(mergeDescendants = true) { stateDescription = menuState }
                } else {
                    Modifier
                },
        )
        if (expanded) {
            val position = remember {
                object : PopupPositionProvider {
                    override fun calculatePosition(
                        anchorBounds: IntRect,
                        windowSize: IntSize,
                        layoutDirection: LayoutDirection,
                        popupContentSize: IntSize,
                    ): IntOffset = dropdownPosition(anchorBounds, windowSize, popupContentSize)
                }
            }
            Popup(
                popupPositionProvider = position,
                onDismissRequest = dismiss,
                properties = PopupProperties(focusable = true),
            ) {
                Surface(
                    modifier =
                        Modifier.exposedDropdownSize().padding(vertical = 4.dp).onPreviewKeyEvent {
                            event ->
                            val escape = event.key == Key.Escape && event.type == KeyEventType.KeyUp
                            if (escape) dismiss()
                            escape
                        },
                    shape = GroupShape,
                    color = PaletteTokens.MenuPanel,
                    contentColor = MaterialTheme.colorScheme.onSurface,
                    shadowElevation = 8.dp,
                    border = BorderStroke(Dimens.thinBorderWidth, PaletteTokens.MenuEdge),
                ) {
                    Column(
                        Modifier.verticalScroll(rememberScrollState()).padding(vertical = 4.dp)
                    ) {
                        options.forEach { option ->
                            key(option.id) {
                                DropdownOptionRow(option, option.id == selectedId) {
                                    if (requested) {
                                        dismiss()
                                        onSelect(option.id)
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

internal fun canOpenDropdown(enabled: Boolean, hasEnabledOption: Boolean): Boolean =
    enabled && hasEnabledOption

/** Only for a keyboard. After a touch, the focus says nothing to the user. */
internal fun showsDropdownFocus(focused: Boolean, inputMode: InputMode): Boolean =
    focused && inputMode == InputMode.Keyboard

internal fun dropdownPosition(anchor: IntRect, window: IntSize, menu: IntSize): IntOffset {
    val x = anchor.left.coerceIn(0, (window.width - menu.width).coerceAtLeast(0))
    val y =
        if (anchor.bottom + menu.height <= window.height) anchor.bottom
        else (anchor.top - menu.height).coerceAtLeast(0)
    return IntOffset(x, y)
}

@Composable
private fun DropdownAnchor(
    label: String?,
    value: String,
    canOpen: Boolean,
    expanded: Boolean,
    modifier: Modifier,
) {
    var focused by remember { mutableStateOf(false) }
    val highlighted =
        expanded || showsDropdownFocus(focused, LocalInputModeManager.current.inputMode)
    val colors = MaterialTheme.colorScheme
    val accent = colors.positive
    OutlinedPanel(
        modifier = Modifier.onFocusChanged { focused = it.isFocused }.then(modifier).fillMaxWidth(),
        color = colors.surfaceContainer,
        border =
            BorderStroke(
                if (highlighted) 2.dp else 1.dp,
                if (highlighted) accent else colors.outlineVariant,
            ),
    ) {
        Row(
            Modifier.height(IntrinsicSize.Min).heightIn(min = 56.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Column(Modifier.weight(1f).padding(horizontal = 16.dp, vertical = 8.dp)) {
                if (label != null) {
                    Text(
                        label,
                        style = MaterialTheme.typography.bodySmall,
                        color = colors.onSurfaceVariant,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
                Text(
                    value,
                    style = MaterialTheme.typography.bodyLarge,
                    color = colors.onSurface,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            if (canOpen) {
                Box(Modifier.width(56.dp).fillMaxHeight(), contentAlignment = Alignment.Center) {
                    Icon(
                        imageVector =
                            if (expanded) Icons.Rounded.ExpandLess else Icons.Rounded.ExpandMore,
                        contentDescription = null,
                        tint = if (expanded) accent else PaletteTokens.Chevron,
                    )
                }
            }
        }
    }
}

@Composable
private fun DropdownOptionRow(option: DropdownOption, isSelected: Boolean, onClick: () -> Unit) {
    val colors = MaterialTheme.colorScheme
    val tag = option.testTag?.let { Modifier.testTag(it) } ?: Modifier
    DropdownMenuItem(
        modifier =
            tag.heightIn(min = if (option.subtitle == null) 48.dp else 64.dp).semantics {
                selected = isSelected
            },
        enabled = option.enabled,
        onClick = onClick,
        contentPadding = PaddingValues(horizontal = 16.dp),
        leadingIcon = option.icon,
        trailingIcon = {
            Box(Modifier.size(24.dp)) {
                if (isSelected) {
                    Icon(Icons.Rounded.Check, null, tint = colors.positive)
                }
            }
        },
        text = {
            Column {
                Text(
                    option.title,
                    style = MaterialTheme.typography.titleMedium,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                option.subtitle?.let {
                    Text(
                        it,
                        style = MaterialTheme.typography.bodyMedium,
                        color = colors.onSurfaceVariant,
                    )
                }
            }
        },
        colors = menuItemColors.copy(disabledTextColor = colors.onSurfaceVariant),
    )
}

/** Compatibility for the API access editor until its Part 2 screen migration. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun MullvadExposedDropdownMenuBox(
    modifier: Modifier = Modifier,
    label: String,
    title: String,
    colors: TextFieldColors,
    content: @Composable ColumnScope.(onClick: () -> Unit) -> Unit,
) {
    var expanded by remember { mutableStateOf(false) }
    ExposedDropdownMenuBox(
        expanded = expanded,
        onExpandedChange = { expanded = it },
        modifier = modifier.clickable { expanded = !expanded },
    ) {
        TextField(
            modifier =
                Modifier.fillMaxWidth()
                    .menuAnchor(ExposedDropdownMenuAnchorType.PrimaryNotEditable, true),
            readOnly = true,
            value = title,
            onValueChange = { /* Do nothing */ },
            label = { Text(text = label) },
            trailingIcon = { ExposedDropdownMenuDefaults.TrailingIcon(expanded = expanded) },
            colors = colors,
        )
        ExposedDropdownMenu(
            expanded = expanded,
            onDismissRequest = { expanded = false },
            modifier = Modifier.background(MaterialTheme.colorScheme.secondaryContainer),
        ) {
            content { expanded = false }
        }
    }
}

@Composable
fun MullvadDropdownMenuItem(
    text: String,
    style: TextStyle = MaterialTheme.typography.bodyLarge,
    onClick: () -> Unit,
    content: @Composable (() -> Unit)? = null,
) {
    DropdownMenuItem(
        leadingIcon = content,
        colors = menuItemColors,
        text = { Text(text = text, style = style) },
        onClick = onClick,
    )
}

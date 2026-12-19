package net.mullvad.mullvadvpn.lib.ui.component

import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource

@Composable
fun MullvadSearchBar(
    searchTerm: String,
    enabled: Boolean,
    onSearchInputChanged: (String) -> Unit,
    hideKeyboard: () -> Unit,
    onGoBack: () -> Unit,
    modifier: Modifier = Modifier,
) {
    SearchField(
        query = searchTerm,
        placeholder = stringResource(R.string.search_placeholder),
        enabled = enabled,
        onChange = onSearchInputChanged,
        onSearch = hideKeyboard,
        onBack = onGoBack,
        modifier = modifier,
    )
}

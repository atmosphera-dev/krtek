package net.mullvad.mullvadvpn.feature.serveripoverride.impl.importbytext

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.SnackbarHostState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextDirection
import androidx.compose.ui.tooling.preview.Preview
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.compose.dropUnlessResumed
import kotlinx.coroutines.launch
import net.mullvad.mullvadvpn.core.Navigator
import net.mullvad.mullvadvpn.feature.serveripoverride.api.ImportOverrideByTextNavResult
import net.mullvad.mullvadvpn.feature.serveripoverride.impl.toMessage
import net.mullvad.mullvadvpn.lib.common.compose.CollectSideEffectWithLifecycle
import net.mullvad.mullvadvpn.lib.common.compose.showSnackbarImmediately
import net.mullvad.mullvadvpn.lib.ui.component.ScaffoldWithSmallTopBar
import net.mullvad.mullvadvpn.lib.ui.component.button.NavigateCloseIconButton
import net.mullvad.mullvadvpn.lib.ui.component.textfield.MultilinePanelField
import net.mullvad.mullvadvpn.lib.ui.designsystem.TopBarTextAction
import net.mullvad.mullvadvpn.lib.ui.resource.R
import net.mullvad.mullvadvpn.lib.ui.tag.SERVER_IP_OVERRIDES_IMPORT_BY_TEXT_IMPORT_BUTTON_TEST_TAG
import net.mullvad.mullvadvpn.lib.ui.tag.SERVER_IP_OVERRIDES_TEXT_INPUT_TEST_TAG
import net.mullvad.mullvadvpn.lib.ui.theme.AppTheme
import net.mullvad.mullvadvpn.lib.ui.theme.Dimens
import org.koin.androidx.compose.koinViewModel

@Preview
@Composable
private fun PreviewImportOverridesByText() {
    AppTheme {
        ImportOverridesByTextScreen(
            snackbarHostState = SnackbarHostState(),
            onNavigateBack = {},
            onImportClicked = {},
            text = "",
            onTextChange = {},
        )
    }
}

@Composable
fun ImportOverridesByText(navigator: Navigator) {
    val vm = koinViewModel<ImportOverridesByTextViewModel>()
    val state by vm.uiState.collectAsStateWithLifecycle()
    val snackbarHostState = remember { SnackbarHostState() }
    val scope = rememberCoroutineScope()
    val resources = LocalResources.current
    CollectSideEffectWithLifecycle(vm.uiSideEffect) { error ->
        if (error == null) {
            navigator.goBack(result = ImportOverrideByTextNavResult)
        } else {
            scope.launch {
                snackbarHostState.showSnackbarImmediately(message = error.toMessage(resources))
            }
        }
    }
    ImportOverridesByTextScreen(
        snackbarHostState = snackbarHostState,
        onNavigateBack = dropUnlessResumed { navigator.goBack() },
        onImportClicked = vm::importText,
        text = state.text,
        onTextChange = vm::updateText,
        busy = state.busy,
    )
}

@Composable
fun ImportOverridesByTextScreen(
    snackbarHostState: SnackbarHostState,
    onNavigateBack: () -> Unit,
    onImportClicked: () -> Unit,
    text: String,
    onTextChange: (String) -> Unit,
    busy: Boolean = false,
) {
    val keyboard = LocalSoftwareKeyboardController.current
    BackHandler(enabled = busy) {}
    ScaffoldWithSmallTopBar(
        appBarTitle = stringResource(R.string.import_overrides_text_title),
        allowTitleBelowActions = true,
        snackbarHostState = snackbarHostState,
        navigationIcon = {
            NavigateCloseIconButton(enabled = !busy, onNavigateClose = onNavigateBack)
        },
        actions = {
            TopBarTextAction(
                modifier =
                    Modifier.testTag(SERVER_IP_OVERRIDES_IMPORT_BY_TEXT_IMPORT_BUTTON_TEST_TAG),
                text = stringResource(R.string.import_overrides_import),
                enabled = text.isNotBlank(),
                busy = busy,
                onClick =
                    dropUnlessResumed {
                        keyboard?.hide()
                        onImportClicked()
                    },
            )
        },
    ) { modifier ->
        MultilinePanelField(
            modifier =
                modifier
                    .padding(Dimens.sideMarginNew)
                    .testTag(SERVER_IP_OVERRIDES_TEXT_INPUT_TEST_TAG),
            text = text,
            onChange = onTextChange,
            enabled = !busy,
            placeholder = stringResource(R.string.import_override_textfield_placeholder),
            textStyle = MaterialTheme.typography.bodyLarge.copy(textDirection = TextDirection.Ltr),
        )
    }
}

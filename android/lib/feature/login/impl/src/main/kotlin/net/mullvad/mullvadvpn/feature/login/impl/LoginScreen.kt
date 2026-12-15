package net.mullvad.mullvadvpn.feature.login.impl

import android.content.res.Resources
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.foundation.Image
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.requiredHeight
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.Visibility
import androidx.compose.material.icons.outlined.VisibilityOff
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.SnackbarDuration
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.Modifier
import androidx.compose.ui.autofill.ContentType
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.contentType
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.style.TextDirection
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.tooling.preview.Preview
import androidx.compose.ui.tooling.preview.PreviewParameter
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.compose.dropUnlessResumed
import kotlin.time.Duration.Companion.seconds
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import net.mullvad.mullvadvpn.core.LocalResultStore
import net.mullvad.mullvadvpn.core.Navigator
import net.mullvad.mullvadvpn.feature.home.api.ConnectNavKey
import net.mullvad.mullvadvpn.feature.home.api.OutOfTimeNavKey
import net.mullvad.mullvadvpn.feature.home.api.WelcomeNavKey
import net.mullvad.mullvadvpn.feature.login.api.ApiUnreachableInfoDialogResult
import net.mullvad.mullvadvpn.feature.login.api.ApiUnreachableNavKey
import net.mullvad.mullvadvpn.feature.login.api.CreateAccountConfirmationNavKey
import net.mullvad.mullvadvpn.feature.login.api.DeviceListNavKey
import net.mullvad.mullvadvpn.feature.login.api.LoginAction
import net.mullvad.mullvadvpn.feature.settings.api.SettingsNavKey
import net.mullvad.mullvadvpn.lib.common.compose.ACCOUNT_NUMBER_CHUNK_SIZE
import net.mullvad.mullvadvpn.lib.common.compose.CollectSideEffectWithLifecycle
import net.mullvad.mullvadvpn.lib.common.compose.accountNumberKeyboardType
import net.mullvad.mullvadvpn.lib.common.compose.accountNumberVisualTransformation
import net.mullvad.mullvadvpn.lib.common.compose.clickableAnnotatedString
import net.mullvad.mullvadvpn.lib.common.compose.dropUnlessResumed
import net.mullvad.mullvadvpn.lib.common.compose.isDirectionCenter
import net.mullvad.mullvadvpn.lib.common.compose.isDirectionRight
import net.mullvad.mullvadvpn.lib.common.compose.showSnackbarImmediately
import net.mullvad.mullvadvpn.lib.ui.component.ScaffoldWithTopBar
import net.mullvad.mullvadvpn.lib.ui.designsystem.MullvadCircularProgressIndicatorLarge
import net.mullvad.mullvadvpn.lib.ui.designsystem.PrimaryTextButton
import net.mullvad.mullvadvpn.lib.ui.designsystem.VariantButton
import net.mullvad.mullvadvpn.lib.ui.resource.R
import net.mullvad.mullvadvpn.lib.ui.tag.LOGIN_BUTTON_TEST_TAG
import net.mullvad.mullvadvpn.lib.ui.tag.LOGIN_INPUT_TEST_TAG
import net.mullvad.mullvadvpn.lib.ui.tag.LOGIN_REVEAL_INPUT_BUTTON_TEST_TAG
import net.mullvad.mullvadvpn.lib.ui.tag.LOGIN_SCREEN_DELETE_ACCOUNT_HISTORY_TEST_TAG
import net.mullvad.mullvadvpn.lib.ui.tag.LOGIN_TITLE_TEST_TAG
import net.mullvad.mullvadvpn.lib.ui.theme.AppTheme
import net.mullvad.mullvadvpn.lib.ui.theme.Dimens
import net.mullvad.mullvadvpn.lib.ui.theme.LocalAppMascotHelmet
import net.mullvad.mullvadvpn.lib.ui.theme.color.positive
import net.mullvad.mullvadvpn.lib.ui.theme.shape.FieldShape
import org.koin.androidx.compose.koinViewModel

@Preview("Default|Loading.LoggingIn|Loading.CreatingAccount|LoginError|Success")
@Composable
private fun PreviewLoginScreen(
    @PreviewParameter(LoginUiStatePreviewParameterProvider::class) state: LoginUiState
) {
    AppTheme {
        LoginScreen(
            state = state,
            snackbarHostState = SnackbarHostState(),
            onLoginClick = {},
            onCreateAccountClick = {},
            onDeleteHistoryClick = {},
            onAccountNumberChange = {},
            onSettingsClick = {},
            onShowApiUnreachableDialog = {},
        )
    }
}

private val LAST_CHAR_VISIBILITY_TIMEOUT = 2.seconds
private val LoginMascotHeight = 200.dp
private val MascotArtworkHeight = 252.dp
private const val LoginMascotViewportFraction = 0.28f
private val AccountFieldHeight = 64.dp
private const val AccountNumberPlaceholder = "0000 0000 0000 0000"

@Composable
fun Login(
    navigator: Navigator,
    accountNumber: String? = null,
    vm: LoginViewModel = koinViewModel(),
) {
    val state by vm.uiState.collectAsStateWithLifecycle()

    // Login with argument, e.g. when user comes from Too Many Devices screen
    LaunchedEffect(accountNumber) {
        if (accountNumber != null) {
            vm.onAccountNumberChange(accountNumber)
            vm.login(accountNumber)
        }
    }

    val resources = LocalResources.current
    val snackbarHostState = remember { SnackbarHostState() }
    val scope = rememberCoroutineScope()

    LocalResultStore.current.consumeResult<CreateAccountConfirmationDialogResult> { result ->
        if (result.confirmed) vm.onCreateAccountConfirmed()
    }

    LocalResultStore.current.consumeResult<ApiUnreachableInfoDialogResult> {
        when (it) {
            ApiUnreachableInfoDialogResult.Error ->
                scope.launch {
                    snackbarHostState.showSnackbarImmediately(
                        message = resources.getString(R.string.error_occurred)
                    )
                }
            is ApiUnreachableInfoDialogResult.Success -> {
                when (it.arg.action) {
                    LoginAction.LOGIN -> vm.login(state.accountNumberInput)
                    LoginAction.CREATE_ACCOUNT -> vm.onCreateAccountClick()
                }
            }
        }
    }

    CollectSideEffectWithLifecycle(vm.uiSideEffect) {
        when (it) {
            LoginUiSideEffect.NavigateToWelcome ->
                navigator.navigate(WelcomeNavKey, clearBackStack = true)
            is LoginUiSideEffect.NavigateToConnect ->
                navigator.navigate(ConnectNavKey, clearBackStack = true)
            is LoginUiSideEffect.TooManyDevices ->
                navigator.navigate(DeviceListNavKey(it.accountNumber))
            LoginUiSideEffect.NavigateToOutOfTime ->
                navigator.navigate(OutOfTimeNavKey, clearBackStack = true)
            LoginUiSideEffect.NavigateToCreateAccountConfirmation ->
                navigator.navigate(CreateAccountConfirmationNavKey)
            LoginUiSideEffect.GenericError ->
                launch {
                    snackbarHostState.showSnackbarImmediately(
                        message = resources.getString(R.string.error_occurred)
                    )
                }
            is LoginUiSideEffect.CreateAccount ->
                launch {
                    snackbarHostState.showCreateAccountSnackbar(it, resources) {
                        snackbarHostState.currentSnackbarData?.dismiss()
                        navigator.navigate(ApiUnreachableNavKey(LoginAction.CREATE_ACCOUNT))
                    }
                }
        }
    }
    LoginScreen(
        state = state,
        snackbarHostState = snackbarHostState,
        onLoginClick = vm::login,
        onCreateAccountClick = vm::onCreateAccountClick,
        onDeleteHistoryClick = vm::clearAccountHistory,
        onAccountNumberChange = vm::onAccountNumberChange,
        onSettingsClick = dropUnlessResumed { navigator.navigate(SettingsNavKey) },
        onShowApiUnreachableDialog =
            dropUnlessResumed { action: LoginAction ->
                navigator.navigate(ApiUnreachableNavKey(action = action))
            },
    )
}

@Composable
private fun LoginScreen(
    state: LoginUiState,
    snackbarHostState: SnackbarHostState = SnackbarHostState(),
    onLoginClick: (String) -> Unit,
    onCreateAccountClick: () -> Unit,
    onDeleteHistoryClick: () -> Unit,
    onAccountNumberChange: (String) -> Unit,
    onSettingsClick: () -> Unit,
    onShowApiUnreachableDialog: (LoginAction) -> Unit,
) {
    ScaffoldWithTopBar(
        snackbarHostState = snackbarHostState,
        topBarColor = MaterialTheme.colorScheme.background,
        iconTintColor = MaterialTheme.colorScheme.onBackground,
        onSettingsClicked = onSettingsClick,
        enabled = state.loginState is LoginState.Idle,
        onAccountClicked = null,
        title = {
            Text(
                stringResource(R.string.app_name),
                modifier = Modifier.semantics { heading() },
                color = MaterialTheme.colorScheme.positive,
                style = MaterialTheme.typography.headlineSmall.copy(fontSize = 26.sp),
                maxLines = 1,
            )
        },
    ) {
        val scrollState = rememberScrollState()
        BoxWithConstraints(
            modifier =
                Modifier.padding(it)
                    .imePadding()
                    .padding(horizontal = Dimens.sideMarginNew)
                    .fillMaxSize()
        ) {
            val mascotHeight = loginMascotHeight(maxHeight)
            Column(Modifier.verticalScroll(scrollState).padding(bottom = Dimens.groupSpacing)) {
                LoginMascot(mascotHeight)
                LoginHeading(state.loginState)
                LoginInput(
                    state,
                    onLoginClick,
                    onAccountNumberChange,
                    onDeleteHistoryClick,
                    onShowApiUnreachableDialog,
                )
                LoginActions(state, onLoginClick, onCreateAccountClick)
            }
        }
    }
}

@Composable
private fun LoginMascot(height: Dp) {
    val helmetRes = LocalAppMascotHelmet.current
    val artworkModifier =
        Modifier.fillMaxWidth().requiredHeight(height * (MascotArtworkHeight / LoginMascotHeight))
    Box(
        modifier = Modifier.fillMaxWidth().height(height).clipToBounds(),
        contentAlignment = Alignment.Center,
    ) {
        Image(
            painterResource(
                if (helmetRes == null) R.drawable.krtek_mascot
                else R.drawable.main_mascot_disconnected
            ),
            contentDescription = null,
            modifier = artworkModifier,
            contentScale = ContentScale.Crop,
        )
        if (helmetRes != null) {
            Image(
                painterResource(helmetRes),
                contentDescription = null,
                modifier = artworkModifier,
                contentScale = ContentScale.Crop,
            )
        }
    }
}

internal fun loginMascotHeight(viewportHeight: Dp): Dp =
    (viewportHeight * LoginMascotViewportFraction).coerceAtMost(LoginMascotHeight)

@Composable
private fun LoginHeading(state: LoginState) {
    Row(
        modifier = Modifier.fillMaxWidth().padding(vertical = Dimens.groupSpacing),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(Dimens.smallPadding),
    ) {
        Text(
            text = state.title(),
            style = MaterialTheme.typography.headlineLarge,
            color = MaterialTheme.colorScheme.onBackground,
            modifier = Modifier.weight(1f).testTag(LOGIN_TITLE_TEST_TAG).semantics { heading() },
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
        LoginIcon(state)
    }
}

@Composable
private fun LoginActions(
    state: LoginUiState,
    onLoginClick: (String) -> Unit,
    onCreateAccountClick: () -> Unit,
) {
    Column(
        modifier = Modifier.fillMaxWidth().padding(top = Dimens.sectionSpacing),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(Dimens.smallPadding),
    ) {
        VariantButton(
            isEnabled = state.loginButtonEnabled,
            onClick = { onLoginClick(state.accountNumberInput) },
            text = stringResource(R.string.log_in),
            modifier = Modifier.testTag(LOGIN_BUTTON_TEST_TAG),
        )
        OrDivider()
        PrimaryTextButton(
            modifier = Modifier.align(Alignment.CenterHorizontally),
            text = stringResource(R.string.create_new_account),
            isEnabled = state.loginState is LoginState.Idle,
            onClick = onCreateAccountClick,
        )
    }
}

@Composable
private fun OrDivider() {
    Row(
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(Dimens.mediumPadding),
    ) {
        HorizontalDivider(
            modifier = Modifier.weight(1f),
            color = MaterialTheme.colorScheme.outline,
        )
        Text(
            stringResource(R.string.divier_or),
            style = MaterialTheme.typography.bodyMedium,
        )
        HorizontalDivider(
            modifier = Modifier.weight(1f),
            color = MaterialTheme.colorScheme.outline,
        )
    }
}

@Composable
private fun LoginInput(
    state: LoginUiState,
    onLoginClick: (String) -> Unit,
    onAccountNumberChange: (String) -> Unit,
    onDeleteHistoryClick: () -> Unit,
    onShowApiUnreachableDialog: (LoginAction) -> Unit,
) {
    var showPassword by remember { mutableStateOf(false) }
    var showLastChars by remember { mutableStateOf(false) }
    var charsToShow by remember { mutableIntStateOf(1) }

    // If we get an error when logging in we need to reset the number of chars we show to 1.
    if (state.loginState.isError()) {
        charsToShow = 1
    }

    LaunchedEffect(state.accountNumberInput) {
        showLastChars = true
        delay(LAST_CHAR_VISIBILITY_TIMEOUT)
        // If the input changed because we came from the history entry we don't want to hide
        // when we log in.
        showLastChars = charsToShow == ACCOUNT_NUMBER_CHUNK_SIZE
    }

    AccountNumberField(
        state = state,
        showPassword = showPassword,
        showLast = if (showLastChars) charsToShow else 0,
        onToggleVisibility = { showPassword = !showPassword },
        onAccountNumberChange = onAccountNumberChange,
        onSubmit = { onLoginClick(state.accountNumberInput) },
    )

    val lastUsedAccount = state.lastUsedAccount
    if (lastUsedAccount != null && state.loginState is LoginState.Idle) {
        CompositionLocalProvider(LocalLayoutDirection provides LayoutDirection.Ltr) {
            AccountHistoryChip(
                accountNumber = lastUsedAccount.value,
                onClick = {
                    charsToShow = ACCOUNT_NUMBER_CHUNK_SIZE
                    onAccountNumberChange(lastUsedAccount.value)
                    onLoginClick(lastUsedAccount.value)
                },
                onDeleteClick = onDeleteHistoryClick,
            )
        }
    }

    val text = state.loginState.supportingText(onShowApiUnreachableDialog)
    AnimatedVisibility(text != null) {
        SupportingText(
            Modifier.padding(top = Dimens.tinyPadding),
            text = text ?: AnnotatedString(""),
        )
    }
}

@Composable
@OptIn(ExperimentalComposeUiApi::class)
private fun AccountNumberField(
    state: LoginUiState,
    showPassword: Boolean,
    showLast: Int,
    onToggleVisibility: () -> Unit,
    onAccountNumberChange: (String) -> Unit,
    onSubmit: () -> Unit,
) {
    val revealInputRequester = remember { FocusRequester() }
    val inputRequester = remember { FocusRequester() }
    val inputDescription = stringResource(R.string.login_description)
    val idle = state.loginState is LoginState.Idle
    val style =
        MaterialTheme.typography.bodyLarge.copy(
            textDirection = TextDirection.Ltr,
            fontFeatureSettings = "tnum",
            fontWeight = FontWeight.SemiBold,
            fontSize = 20.sp,
        )

    AccountNumberLabel()
    OutlinedTextField(
        modifier =
            Modifier.semantics {
                    contentType = ContentType.Password
                    contentDescription = inputDescription
                }
                .focusRequester(inputRequester)
                .onPreviewKeyEvent { keyEvent ->
                    if (keyEvent.type == KeyEventType.KeyDown && keyEvent.isDirectionRight) {
                        revealInputRequester.requestFocus()
                        true
                    } else {
                        false
                    }
                }
                .fillMaxWidth()
                .heightIn(min = AccountFieldHeight)
                .testTag(LOGIN_INPUT_TEST_TAG),
        value =
            if (state.loginState is LoginState.Loading.CreatingAccount) ""
            else state.accountNumberInput,
        onValueChange = onAccountNumberChange,
        singleLine = true,
        trailingIcon = {
            RevealAccountNumberButton(
                showPassword,
                idle,
                inputRequester,
                revealInputRequester,
                onToggleVisibility,
            )
        },
        placeholder = {
            Text(
                text =
                    if (state.loginState == LoginState.Loading.CreatingAccount) {
                        stringResource(R.string.generating_account_number)
                    } else {
                        AccountNumberPlaceholder
                    },
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                style = style.copy(fontWeight = FontWeight.Normal),
            )
        },
        keyboardActions = KeyboardActions(onDone = { onSubmit() }),
        keyboardOptions =
            KeyboardOptions(
                autoCorrectEnabled = false,
                imeAction = if (state.loginButtonEnabled) ImeAction.Done else ImeAction.None,
                keyboardType = KeyboardType.accountNumberKeyboardType(LocalContext.current),
            ),
        visualTransformation =
            remember(showPassword, showLast) {
                accountNumberVisualTransformation(showPassword, showLastX = showLast)
            },
        enabled = idle,
        textStyle = style,
        shape = FieldShape,
        colors = accountFieldColors(),
        isError = state.loginState.isError(),
    )
}

@Composable
private fun AccountNumberLabel() {
    Text(
        text = stringResource(R.string.account_number),
        modifier = Modifier.padding(start = Dimens.tinyPadding, bottom = Dimens.smallPadding),
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        style = MaterialTheme.typography.bodyMedium,
        maxLines = 1,
        overflow = TextOverflow.Ellipsis,
    )
}

@Composable
private fun accountFieldColors() =
    with(MaterialTheme.colorScheme) {
        OutlinedTextFieldDefaults.colors(
            focusedContainerColor = surfaceContainer,
            unfocusedContainerColor = surfaceContainer,
            disabledContainerColor = surfaceContainer,
            errorContainerColor = surfaceContainer,
            focusedBorderColor = positive,
            unfocusedBorderColor = outline,
            disabledBorderColor = outlineVariant,
            disabledTextColor = onSurface,
            focusedTrailingIconColor = onSurface,
            unfocusedTrailingIconColor = onSurface,
            cursorColor = positive,
        )
    }

@Composable
private fun RevealAccountNumberButton(
    showPassword: Boolean,
    enabled: Boolean,
    inputRequester: FocusRequester,
    revealInputRequester: FocusRequester,
    onClick: () -> Unit,
) {
    IconButton(
        modifier =
            Modifier.padding(end = Dimens.smallPadding)
                .focusRequester(revealInputRequester)
                .focusProperties { start = inputRequester }
                .onPreviewKeyEvent { keyEvent ->
                    if (keyEvent.type == KeyEventType.KeyUp && keyEvent.isDirectionCenter) {
                        onClick()
                        true
                    } else false
                }
                .testTag(LOGIN_REVEAL_INPUT_BUTTON_TEST_TAG),
        enabled = enabled,
        onClick = onClick,
    ) {
        Icon(
            imageVector =
                if (showPassword) Icons.Outlined.VisibilityOff else Icons.Outlined.Visibility,
            contentDescription =
                stringResource(
                    if (showPassword) R.string.hide_account_number else R.string.show_account_number
                ),
        )
    }
}

@Composable
private fun LoginIcon(loginState: LoginState, modifier: Modifier = Modifier) {
    Box(contentAlignment = Alignment.Center, modifier = modifier) {
        when (loginState) {
            is LoginState.Idle ->
                if (loginState.loginUiStateError != null) {
                    Image(
                        painter = painterResource(id = R.drawable.icon_fail),
                        contentDescription = stringResource(id = R.string.login_fail_title),
                    )
                } else {
                    // If view is Idle, we display empty box to keep the same size as other states
                }
            is LoginState.Loading -> MullvadCircularProgressIndicatorLarge()
            LoginState.Success ->
                Image(
                    painter = painterResource(id = R.drawable.icon_success),
                    contentDescription = stringResource(id = R.string.logged_in_title),
                )
        }
    }
}

@Composable
private fun LoginState.title(): String =
    stringResource(
        id =
            when (this) {
                is LoginState.Idle ->
                    when (this.loginUiStateError) {
                        is LoginUiStateError.LoginError -> R.string.login_fail_title
                        null -> R.string.log_in
                    }
                is LoginState.Loading.LoggingIn -> R.string.logging_in_title
                is LoginState.Loading.CreatingAccount -> R.string.creating_new_account
                LoginState.Success -> R.string.logged_in_title
            }
    )

@Composable
private fun SupportingText(modifier: Modifier = Modifier, text: AnnotatedString) {
    Text(
        modifier = modifier,
        text = text,
        style = MaterialTheme.typography.labelLarge,
        color = MaterialTheme.colorScheme.error,
    )
}

@Composable
@Suppress("CyclomaticComplexMethod")
private fun LoginState.supportingText(
    onShowApiUnreachableDialog: (LoginAction) -> Unit
): AnnotatedString? =
    when (this) {
        is LoginState.Idle if loginUiStateError is LoginUiStateError.LoginError.ApiUnreachable ->
            apiUnreachableText(onShowApiUnreachableDialog)
        is LoginState.Idle -> {
            when (loginUiStateError) {
                LoginUiStateError.LoginError.InvalidCredentials,
                is LoginUiStateError.LoginError.InvalidInput -> R.string.login_fail_description
                LoginUiStateError.LoginError.NoInternetConnection -> R.string.no_internet_connection
                LoginUiStateError.LoginError.ApiUnreachable -> R.string.api_unreachable
                LoginUiStateError.LoginError.TooManyAttempts ->
                    R.string.login_error_too_many_attempts
                is LoginUiStateError.LoginError.Unknown -> R.string.error_occurred
                null -> null
                LoginUiStateError.LoginError.Empty -> R.string.login_fail_empty
            }?.toAnnotatedString()
        }
        is LoginState.Loading.CreatingAccount -> null
        is LoginState.Loading.LoggingIn -> null
        LoginState.Success -> null
    }

@Composable
private fun apiUnreachableText(onShowApiUnreachableDialog: (LoginAction) -> Unit): AnnotatedString =
    clickableAnnotatedString(
        text = stringResource(R.string.login_error_api_unreachable),
        argument = stringResource(R.string.read_more_here),
        linkStyle =
            SpanStyle(
                color = MaterialTheme.colorScheme.onPrimary,
                textDecoration = TextDecoration.Underline,
            ),
        onClick = { onShowApiUnreachableDialog(LoginAction.LOGIN) },
    )

@Composable
private fun Int.toAnnotatedString(): AnnotatedString = AnnotatedString(stringResource(this))

@Composable
private fun AccountHistoryChip(
    accountNumber: String,
    onClick: () -> Unit,
    onDeleteClick: () -> Unit,
) {
    val transformedText =
        remember(accountNumber) {
            accountNumberVisualTransformation(false, showLastX = ACCOUNT_NUMBER_CHUNK_SIZE)
                .filter(AnnotatedString(accountNumber))
                .text
        }

    Row(
        modifier =
            Modifier.padding(top = Dimens.smallPadding)
                .clip(CircleShape)
                .border(Dimens.thinBorderWidth, MaterialTheme.colorScheme.outline, CircleShape),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(
            modifier =
                Modifier.weight(1f, fill = false)
                    .clickable(role = Role.Button, onClick = onClick)
                    .heightIn(min = 48.dp)
                    .padding(horizontal = Dimens.mediumPadding),
            contentAlignment = Alignment.Center,
        ) {
            Text(
                text = transformedText,
                overflow = TextOverflow.Ellipsis,
                style =
                    MaterialTheme.typography.bodyMedium.copy(
                        fontFeatureSettings = "tnum",
                        fontWeight = FontWeight.SemiBold,
                    ),
                maxLines = 1,
            )
        }
        IconButton(
            modifier = Modifier.testTag(LOGIN_SCREEN_DELETE_ACCOUNT_HISTORY_TEST_TAG),
            onClick = onDeleteClick,
        ) {
            Icon(
                imageVector = Icons.Rounded.Close,
                contentDescription = stringResource(R.string.forget_account_number),
                modifier = Modifier.size(18.dp),
                tint = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
    }
}

private suspend fun SnackbarHostState.showCreateAccountSnackbar(
    effect: LoginUiSideEffect.CreateAccount,
    resources: Resources,
    onShowApiUnreachableDialog: () -> Unit,
) {
    val message =
        resources.getString(
            when (effect) {
                LoginUiSideEffect.CreateAccount.ApiUnreachable -> R.string.unable_to_reach_api
                LoginUiSideEffect.CreateAccount.NoInternet -> R.string.no_internet_connection
                LoginUiSideEffect.CreateAccount.TimeOut -> R.string.login_fail_empty
                LoginUiSideEffect.CreateAccount.TooManyAttempts ->
                    R.string.login_error_too_many_attempts
                is LoginUiSideEffect.CreateAccount.Unknown -> R.string.failed_to_create_account
            }
        )
    showSnackbarImmediately(
        message = message,
        if (effect is LoginUiSideEffect.CreateAccount.ApiUnreachable)
            resources.getString(R.string.read_more)
        else null,
        onAction =
            if (effect is LoginUiSideEffect.CreateAccount.ApiUnreachable) {
                { onShowApiUnreachableDialog() }
            } else null,
        duration = SnackbarDuration.Short,
    )
}

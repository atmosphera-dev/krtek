package net.mullvad.mullvadvpn.lib.ui.designsystem

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.wrapContentHeight
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.InlineTextContent
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonColors
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.tooling.preview.Preview
import net.mullvad.mullvadvpn.lib.ui.theme.AppTheme
import net.mullvad.mullvadvpn.lib.ui.theme.Dimens
import net.mullvad.mullvadvpn.lib.ui.theme.color.Alpha20
import net.mullvad.mullvadvpn.lib.ui.theme.color.AlphaInvisible
import net.mullvad.mullvadvpn.lib.ui.theme.color.errorDisabled
import net.mullvad.mullvadvpn.lib.ui.theme.color.positive
import net.mullvad.mullvadvpn.lib.ui.theme.color.primaryDisabled
import net.mullvad.mullvadvpn.lib.ui.theme.color.tertiaryDisabled

@Preview
@Composable
private fun PreviewNegativeButtonEnabled() {
    AppTheme { NegativeButton(onClick = {}, text = "Negative Button") }
}

@Preview
@Composable
private fun PreviewNegativeButtonDisabled() {
    AppTheme { NegativeButton(onClick = {}, text = "Negative Button", isEnabled = false) }
}

@Preview
@Composable
private fun PreviewVariantButtonEnabled() {
    AppTheme { VariantButton(onClick = {}, text = "Variant Button") }
}

@Preview
@Composable
private fun PreviewVariantButtonDisabled() {
    AppTheme { VariantButton(onClick = {}, text = "Variant Button", isEnabled = false) }
}

@Preview
@Composable
private fun PreviewPrimaryButtonEnabled() {
    AppTheme { PrimaryButton(onClick = {}, text = "Primary Button") }
}

@Preview
@Composable
private fun PreviewPrimaryButtonDisabled() {
    AppTheme { PrimaryButton(onClick = {}, text = "Primary Button", isEnabled = false) }
}

@Preview
@Composable
private fun PreviewTextButtonEnabled() {
    AppTheme { PrimaryTextButton(onClick = {}, text = "Text Button") }
}

@Preview
@Composable
private fun PreviewTextButtonDisabled() {
    AppTheme { PrimaryTextButton(onClick = {}, text = "Text Button", isEnabled = false) }
}

@Composable
fun NegativeButton(
    onClick: () -> Unit,
    text: String,
    modifier: Modifier = Modifier,
    colors: ButtonColors =
        ButtonDefaults.buttonColors(
            containerColor = MaterialTheme.colorScheme.error,
            contentColor = MaterialTheme.colorScheme.onError,
            disabledContentColor = MaterialTheme.colorScheme.onSurface.copy(alpha = Alpha20),
            disabledContainerColor = MaterialTheme.colorScheme.errorDisabled,
        ),
    isEnabled: Boolean = true,
    isLoading: Boolean = false,
    contentPadding: PaddingValues? = null,
    fillHeight: Boolean = false,
    content: @Composable (() -> Unit)? = null,
) {
    BaseButton(
        onClick = onClick,
        colors = colors,
        text = AnnotatedString(text),
        modifier = modifier,
        isEnabled = isEnabled,
        isLoading = isLoading,
        trailingIcon = content,
        contentPadding = contentPadding,
        fillHeight = fillHeight,
    )
}

@Suppress("ComposableLambdaParameterNaming")
@Composable
fun VariantButton(
    onClick: () -> Unit,
    text: String,
    modifier: Modifier = Modifier,
    background: Color = MaterialTheme.colorScheme.positive,
    colors: ButtonColors =
        ButtonDefaults.buttonColors(
            containerColor = background,
            contentColor = MaterialTheme.colorScheme.background,
            disabledContentColor = MaterialTheme.colorScheme.onSurface.copy(alpha = Alpha20),
            disabledContainerColor = MaterialTheme.colorScheme.tertiaryDisabled,
        ),
    isEnabled: Boolean = true,
    isLoading: Boolean = false,
    maxLines: Int = 1,
    icon: @Composable (() -> Unit)? = null,
) {
    BaseButton(
        onClick = onClick,
        colors = colors,
        text = AnnotatedString(text),
        modifier = modifier,
        isEnabled = isEnabled,
        isLoading = isLoading,
        maxLines = maxLines,
        trailingIcon = icon,
    )
}

@Composable
fun PrimaryButton(
    onClick: () -> Unit,
    text: String,
    modifier: Modifier = Modifier,
    colors: ButtonColors =
        ButtonDefaults.buttonColors(
            containerColor = MaterialTheme.colorScheme.primary,
            contentColor = MaterialTheme.colorScheme.onPrimary,
            disabledContentColor = MaterialTheme.colorScheme.onPrimary.copy(alpha = Alpha20),
            disabledContainerColor = MaterialTheme.colorScheme.primaryDisabled,
        ),
    isEnabled: Boolean = true,
    isLoading: Boolean = false,
    contentPadding: PaddingValues? = null,
    fillHeight: Boolean = false,
    leadingIcon: @Composable (() -> Unit)? = null,
    trailingIcon: @Composable (() -> Unit)? = null,
) {
    PrimaryButton(
        onClick = onClick,
        text = AnnotatedString(text),
        modifier = modifier,
        colors = colors,
        isEnabled = isEnabled,
        isLoading = isLoading,
        leadingIcon = leadingIcon,
        trailingIcon = trailingIcon,
        contentPadding = contentPadding,
        fillHeight = fillHeight,
    )
}

@Composable
fun PrimaryButton(
    onClick: () -> Unit,
    text: AnnotatedString,
    modifier: Modifier = Modifier,
    inlineContent: Map<String, InlineTextContent> = mapOf(),
    colors: ButtonColors =
        ButtonDefaults.buttonColors(
            containerColor = MaterialTheme.colorScheme.primary,
            contentColor = MaterialTheme.colorScheme.onPrimary,
            disabledContentColor = MaterialTheme.colorScheme.onPrimary.copy(alpha = Alpha20),
            disabledContainerColor = MaterialTheme.colorScheme.primaryDisabled,
        ),
    isEnabled: Boolean = true,
    isLoading: Boolean = false,
    contentPadding: PaddingValues? = null,
    fillHeight: Boolean = false,
    leadingIcon: @Composable (() -> Unit)? = null,
    trailingIcon: @Composable (() -> Unit)? = null,
) {
    BaseButton(
        onClick = onClick,
        colors = colors,
        text = text,
        modifier = modifier,
        isEnabled = isEnabled,
        isLoading = isLoading,
        leadingIcon = leadingIcon,
        trailingIcon = trailingIcon,
        inlineContent = inlineContent,
        contentPadding = contentPadding,
        fillHeight = fillHeight,
    )
}

@Composable
fun PrimaryTextButton(
    onClick: () -> Unit,
    text: String,
    modifier: Modifier = Modifier,
    colors: ButtonColors =
        ButtonDefaults.textButtonColors(
            contentColor = MaterialTheme.colorScheme.positive,
            disabledContentColor = MaterialTheme.colorScheme.onSurfaceVariant,
        ),
    textDecoration: TextDecoration = TextDecoration.None,
    isEnabled: Boolean = true,
    isLoading: Boolean = false,
    contentPadding: PaddingValues = ButtonDefaults.TextButtonContentPadding,
    leadingIcon: @Composable (() -> Unit)? = null,
    trailingIcon: @Composable (() -> Unit)? = null,
) {
    TextButton(
        onClick = onClick,
        modifier = modifier.wrapContentHeight().width(IntrinsicSize.Max),
        colors = colors,
        enabled = isEnabled && !isLoading,
        shape = CircleShape,
        contentPadding = contentPadding,
    ) {
        TextButtonContent(text, textDecoration, isLoading, leadingIcon, trailingIcon)
    }
}

@Composable
private fun TextButtonContent(
    text: String,
    textDecoration: TextDecoration,
    isLoading: Boolean,
    leadingIcon: @Composable (() -> Unit)?,
    trailingIcon: @Composable (() -> Unit)?,
) {
    leadingIcon?.let {
        Box(Modifier.padding(end = Dimens.smallPadding).alpha(if (isLoading) 0f else 1f)) { it() }
    }
    Box(contentAlignment = Alignment.Center) {
        Text(
            text,
            modifier = Modifier.alpha(if (isLoading) 0f else 1f),
            style = MaterialTheme.typography.titleMedium,
            textDecoration = textDecoration,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
        if (isLoading) {
            MullvadCircularProgressIndicatorSmall()
        }
    }
    trailingIcon?.let {
        Box(Modifier.padding(start = Dimens.smallPadding).alpha(if (isLoading) 0f else 1f)) { it() }
    }
}

@Composable
fun NegativeOutlinedButton(
    onClick: () -> Unit,
    text: String,
    modifier: Modifier = Modifier,
    isEnabled: Boolean = true,
    isLoading: Boolean = false,
    leadingIcon: @Composable (() -> Unit)? = null,
    trailingIcon: @Composable (() -> Unit)? = null,
) {
    ColoredOutlinedButton(
        onClick = onClick,
        text = AnnotatedString(text),
        outlineColor = MaterialTheme.colorScheme.error,
        textColor = MaterialTheme.colorScheme.error,
        modifier = modifier,
        isEnabled = isEnabled,
        isLoading = isLoading,
        leadingIcon = leadingIcon,
        trailingIcon = trailingIcon,
    )
}

@Composable
fun PrimaryOutlinedButton(
    onClick: () -> Unit,
    text: AnnotatedString,
    modifier: Modifier = Modifier,
    inlineContent: Map<String, InlineTextContent> = mapOf(),
    isEnabled: Boolean = true,
    isLoading: Boolean = false,
    leadingIcon: @Composable (() -> Unit)? = null,
    trailingIcon: @Composable (() -> Unit)? = null,
) {
    ColoredOutlinedButton(
        onClick = onClick,
        text = text,
        inlineContent = inlineContent,
        outlineColor = MaterialTheme.colorScheme.primary,
        textColor = MaterialTheme.colorScheme.onPrimary,
        modifier = modifier,
        isEnabled = isEnabled,
        isLoading = isLoading,
        leadingIcon = leadingIcon,
        trailingIcon = trailingIcon,
    )
}

@Composable
fun ColoredOutlinedButton(
    onClick: () -> Unit,
    text: AnnotatedString,
    outlineColor: Color,
    textColor: Color,
    modifier: Modifier = Modifier,
    inlineContent: Map<String, InlineTextContent> = mapOf(),
    isEnabled: Boolean = true,
    isLoading: Boolean = false,
    contentPadding: PaddingValues? = null,
    fillHeight: Boolean = false,
    disabledTextColor: Color = textColor.copy(alpha = Alpha20),
    disabledContainerColor: Color = Color.Transparent,
    leadingIcon: @Composable (() -> Unit)? = null,
    trailingIcon: @Composable (() -> Unit)? = null,
) {
    val hasIcon = leadingIcon != null || trailingIcon != null
    val heightModifier = if (fillHeight) modifier else modifier.wrapContentHeight()
    OutlinedButton(
        onClick = onClick,
        shape = CircleShape,
        modifier = heightModifier.width(IntrinsicSize.Max),
        colors =
            ButtonDefaults.outlinedButtonColors(
                contentColor = textColor,
                disabledContentColor = disabledTextColor,
                disabledContainerColor = disabledContainerColor,
            ),
        enabled = !isLoading && isEnabled,
        border = BorderStroke(width = Dimens.outLineButtonBorderWidth, color = outlineColor),
        contentPadding =
            contentPadding
                ?: if (hasIcon) {
                    PaddingValues(vertical = Dimens.buttonSpacing)
                } else {
                    ButtonDefaults.TextButtonContentPadding
                },
    ) {
        BaseButtonContent(
            text = text,
            inlineContent = inlineContent,
            isLoading = isLoading,
            leadingIcon = leadingIcon,
            trailingIcon = trailingIcon,
        )
    }
}

@Suppress("ComposableLambdaParameterNaming")
@Composable
private fun BaseButton(
    onClick: () -> Unit,
    colors: ButtonColors,
    text: AnnotatedString,
    modifier: Modifier = Modifier,
    isEnabled: Boolean = true,
    inlineContent: Map<String, InlineTextContent> = mapOf(),
    isLoading: Boolean = false,
    leadingIcon: @Composable (() -> Unit)? = null,
    trailingIcon: @Composable (() -> Unit)? = null,
    contentPadding: PaddingValues? = null,
    fillHeight: Boolean = false,
    maxLines: Int = 1,
) {
    val hasIcon = leadingIcon != null || trailingIcon != null
    val heightModifier = if (fillHeight) modifier else modifier.wrapContentHeight()
    Button(
        onClick = onClick,
        shape = CircleShape,
        colors = colors,
        enabled = isEnabled && !isLoading,
        contentPadding =
            contentPadding
                ?: if (hasIcon) {
                    PaddingValues(vertical = Dimens.buttonSpacing)
                } else {
                    ButtonDefaults.ContentPadding
                },
        modifier =
            heightModifier
                .fillMaxWidth()
                .then(
                    if (isLoading) Modifier.semantics { contentDescription = text.text }
                    else Modifier
                ),
    ) {
        BaseButtonContent(
            text = text,
            isLoading = isLoading,
            leadingIcon = leadingIcon,
            trailingIcon = trailingIcon,
            inlineContent = inlineContent,
            maxLines = maxLines,
        )
    }
}

@Composable
fun SmallPrimaryButton(
    onClick: () -> Unit,
    text: String,
    modifier: Modifier = Modifier,
    colors: ButtonColors =
        ButtonDefaults.buttonColors(
            containerColor = MaterialTheme.colorScheme.primary,
            contentColor = MaterialTheme.colorScheme.onPrimary,
            disabledContentColor = MaterialTheme.colorScheme.onPrimary.copy(alpha = Alpha20),
            disabledContainerColor = MaterialTheme.colorScheme.primaryDisabled,
        ),
) {
    Button(onClick = onClick, modifier = modifier, colors = colors, shape = CircleShape) {
        Text(text = text, maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

@Composable
private fun RowScope.BaseButtonContent(
    text: AnnotatedString,
    isLoading: Boolean,
    inlineContent: Map<String, InlineTextContent> = mapOf(),
    textDecoration: TextDecoration = TextDecoration.None,
    maxLines: Int = 1,
    leadingIcon: @Composable (() -> Unit)?,
    trailingIcon: @Composable (() -> Unit)?,
) {
    when {
        leadingIcon != null ->
            Box(modifier = Modifier.padding(horizontal = Dimens.mediumPadding)) { leadingIcon() }

        trailingIcon != null ->
            // Used to center the text
            Box(
                modifier = Modifier.padding(horizontal = Dimens.mediumPadding).alpha(AlphaInvisible)
            ) {
                trailingIcon()
            }
    }
    if (isLoading) {
        MullvadCircularProgressIndicatorSmall()
    } else {
        Text(
            text = text,
            textAlign = TextAlign.Center,
            style = MaterialTheme.typography.titleMedium,
            textDecoration = textDecoration,
            maxLines = maxLines,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.weight(1f),
            inlineContent = inlineContent,
        )
    }
    when {
        trailingIcon != null ->
            Box(modifier = Modifier.padding(horizontal = Dimens.mediumPadding)) { trailingIcon() }

        leadingIcon != null ->
            // Used to center the text
            Box(
                modifier = Modifier.padding(horizontal = Dimens.mediumPadding).alpha(AlphaInvisible)
            ) {
                leadingIcon()
            }
    }
}

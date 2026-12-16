package net.mullvad.mullvadvpn.feature.appicon.impl.decoy

import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.input.OffsetMapping
import androidx.compose.ui.text.input.TransformedText
import androidx.compose.ui.text.input.VisualTransformation

internal fun firstLineEmphasisTransformation(emphasis: SpanStyle): VisualTransformation =
    VisualTransformation { input ->
        val firstLineEnd = input.text.lineSequence().first().length
        val display = buildAnnotatedString {
            append(input)
            if (firstLineEnd > 0) addStyle(emphasis, start = 0, end = firstLineEnd)
        }
        TransformedText(display, OffsetMapping.Identity)
    }

package net.mullvad.mullvadvpn.lib.ui.theme.shape

import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Shapes
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.unit.dp

val GroupCornerRadius = 16.dp
val GroupShape = RoundedCornerShape(GroupCornerRadius)
val FieldShape = RoundedCornerShape(4.dp)

val Shapes.chipShape: Shape
    @Composable
    get() {
        return RoundedCornerShape(8.dp)
    }

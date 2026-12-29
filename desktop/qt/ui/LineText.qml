// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick

// One line. What doesn't fit ends with "..." and is in the tooltip.
UiText {
    id: root

    elide: Text.ElideRight
    maximumLineCount: 1

    HoverHandler {
        id: hover
        enabled: root.truncated
    }

    Tip {
        text: root.text
        shown: hover.hovered && root.truncated
    }
}

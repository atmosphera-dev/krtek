// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick

// The line where the user types.
Rectangle {
    id: root

    // `cursorVisible` and `cursorPosition` of the field.
    required property bool shown
    required property int position

    width: 1
    color: Theme.hatYellow
    visible: shown

    SequentialAnimation on opacity {
        running: root.shown && Application.styleHints.cursorFlashTime > 0
        loops: Animation.Infinite
        PropertyAction { value: 1 }
        PauseAnimation { duration: Application.styleHints.cursorFlashTime / 2 }
        PropertyAction { value: 0 }
        PauseAnimation { duration: Application.styleHints.cursorFlashTime / 2 }
    }

    // Not in the middle of a blink while the user types.
    onPositionChanged: opacity = 1
}

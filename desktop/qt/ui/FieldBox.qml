// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick

// The outline of a field that tells its state.
Rectangle {
    id: root

    required property color outline
    property bool invalid: false
    property bool focused: false
    property bool hovered: false

    border.width: focused ? 2 : 1
    border.color: invalid ? Theme.nosePink
        : focused ? Theme.hatYellow
        : !enabled ? Theme.edge
        : hovered ? Theme.chevron
        : outline
}

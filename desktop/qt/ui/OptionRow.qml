// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick

// An option in an `OptionStack`.
BaseRow {
    id: root

    property bool selected: false
    property string subtitle: ""
    // Without this every row has the same height, whatever the width is.
    property bool wraps: true

    level: 1
    leftPadding: 33
    rightPadding: 17
    implicitHeight: Math.max(Theme.rowHeight, implicitContentHeight + 10)
    description: subtitle
    RovingStop.selected: selected
    Accessible.role: Accessible.ListItem
    Accessible.selectable: true
    Accessible.selected: selected
    // Qt has none for an item of a list.
    Accessible.onPressAction: click()

    contentItem: OptionLabel {
        text: root.text
        subtitle: root.subtitle
        wraps: root.wraps
        selected: root.selected
        opacity: root.enabled ? 1 : 0.4
    }
}

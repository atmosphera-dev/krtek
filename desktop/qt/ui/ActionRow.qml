// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts

// A row that does something or opens a page. One that doesn't apply right now is not `enabled`: it is
// dimmed, and never removed.
BaseRow {
    id: root

    required property string title
    property string iconName: ""
    property color iconColor: Theme.hatYellow
    property string subtitle: ""
    property color subtitleColor: Theme.value
    property string value: ""
    property color valueColor: Theme.value
    property bool opensPage: false
    property bool opensBrowser: false

    readonly property bool hasValue: value !== ""

    text: title
    description: opensBrowser ? Tr.now.text("accessibility", "Opens externally")
        : subtitle !== "" && hasValue ? subtitle + ", " + value
        : subtitle + value

    contentItem: RowLayout {
        spacing: 10
        opacity: root.enabled ? 1 : Theme.dimmed

        Icon {
            visible: root.iconName !== ""
            glyph: visible ? root.iconName : "add"
            color: root.iconColor
        }

        // Next to a value the title gets the width it needs, and the value what is left.
        RowTexts {
            Layout.fillWidth: !root.hasValue
            Layout.maximumWidth: root.hasValue ? root.availableWidth * 0.7 : Number.POSITIVE_INFINITY
            title: root.title
            subtitle: root.subtitle
            subtitleColor: root.subtitleColor
        }

        LineText {
            Layout.fillWidth: true
            Layout.minimumWidth: 0
            Layout.maximumWidth: 190
            Layout.alignment: Qt.AlignRight
            Layout.rightMargin: root.opensPage || root.opensBrowser ? 0 : 8
            visible: root.hasValue
            text: root.value
            color: root.valueColor
            horizontalAlignment: Text.AlignRight
            Accessible.ignored: true
        }

        // The drawing starts a third into the icon. A long title can use that space.
        Icon {
            Layout.leftMargin: root.hasValue ? 0 : -6
            visible: root.opensPage
            glyph: "keyboard-arrow-right"
            color: Theme.chevron
        }

        Icon {
            visible: root.opensBrowser
            glyph: "open-in-new"
            size: 22
            color: Theme.chevron
        }
    }
}

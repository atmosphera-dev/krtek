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
    property size iconSize: Qt.size(24, 24)
    property int iconGap: 10
    property string subtitle: ""
    property color subtitleColor: Theme.value
    property string value: ""
    property color valueColor: Theme.value
    property bool opensPage: false
    property bool opensBrowser: false
    // In front of the last icon, for something new. The description has to say what.
    property bool dotted: false
    property string browserIcon: "open-in-new"

    readonly property bool hasValue: value !== ""

    text: title
    description: opensBrowser ? Tr.now.text("accessibility", "Opens externally")
        : subtitle !== "" && hasValue ? subtitle + ", " + value
        : subtitle + value

    contentItem: RowLayout {
        spacing: root.iconGap
        opacity: root.enabled ? 1 : Theme.dimmed

        Icon {
            visible: root.iconName !== ""
            glyph: visible ? root.iconName : "add"
            color: root.iconColor
            implicitWidth: root.iconSize.width
            implicitHeight: root.iconSize.height
        }

        // Next to a value the title gets the width it needs, and the value what is left.
        RowTexts {
            Layout.fillWidth: !root.hasValue
            Layout.maximumWidth: root.hasValue ? root.availableWidth * 0.7 : Number.POSITIVE_INFINITY
            title: root.title
            subtitle: root.subtitle
            subtitleColor: root.subtitleColor
            wraps: root.wraps
        }

        // Takes all of the space that is left, so that the title starts where it does in other rows.
        Item {
            Layout.fillWidth: true
            Layout.minimumWidth: 0
            Layout.fillHeight: true
            Layout.rightMargin: root.opensPage || root.opensBrowser ? 0 : 8
            visible: root.hasValue

            LineText {
                anchors.right: parent.right
                anchors.verticalCenter: parent.verticalCenter
                width: Math.min(implicitWidth, parent.width, 190)
                text: root.value
                color: root.valueColor
                horizontalAlignment: Text.AlignRight
                Accessible.ignored: true
            }
        }

        // The drawing starts a third into the icon. A long title can use that space.
        Icon {
            Layout.leftMargin: root.hasValue ? 0 : -6
            visible: root.opensPage
            glyph: "keyboard-arrow-right"
            color: Theme.chevron
        }

        Dot {
            visible: root.dotted
            implicitWidth: 10
            implicitHeight: 10
            radius: 5
        }

        Icon {
            visible: root.opensBrowser
            glyph: root.browserIcon
            size: root.browserIcon === "open-in-new" ? 22 : 24
            color: root.browserIcon === "open-in-new" ? Theme.chevron : Theme.ink
        }
    }
}

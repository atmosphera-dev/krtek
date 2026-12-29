// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts

// Android's large button, for the footer of an editor, for dialogs and between groups.
BaseButton {
    id: root

    enum Kind { Main, Secondary, Cancel, Destructive, OutlinedDanger }

    // Main goes on, Secondary does something else, Cancel changes nothing, Destructive takes something away
    // for good, and OutlinedDanger ends something, but nothing gets lost.
    property int kind: ActionButton.Secondary
    // At the right end, where the spinner is while it is busy.
    property string iconName: ""
    property bool busy: false
    // It has to wait. It looks as if it was not enabled, but keeps the focus for whoever uses the keyboard.
    property bool waiting: false
    // On a dialog, which has the color that a button has elsewhere.
    property bool raised: false

    // As on the pages that come from Mullvad's app: less space around a text of two lines.
    property bool slim: false

    readonly property bool outlined: kind === ActionButton.Cancel || kind === ActionButton.OutlinedDanger
    readonly property bool usable: enabled && !waiting
    readonly property color ink: !usable ? Theme.value
        : kind === ActionButton.Main || kind === ActionButton.Destructive ? Theme.background
        : kind === ActionButton.OutlinedDanger ? Theme.nosePink
        : Theme.ink

    Layout.fillWidth: true
    implicitWidth: implicitContentWidth + leftPadding + rightPadding
    implicitHeight: Math.max(44, implicitContentHeight + topPadding + bottomPadding)
    horizontalPadding: 16
    verticalPadding: slim ? 4 : 6
    Accessible.description: description

    contentItem: Item {
        implicitWidth: label.implicitWidth + (end.visible ? 2 * end.width : 0)
        implicitHeight: label.implicitHeight

        UiText {
            id: label

            anchors.verticalCenter: parent.verticalCenter
            anchors.left: parent.left
            anchors.right: parent.right
            // The same on both sides, so that the text stays in the middle.
            anchors.leftMargin: end.visible ? end.width : 0
            anchors.rightMargin: anchors.leftMargin
            look: Theme.title
            text: root.text
            color: root.ink
            wrapMode: Text.Wrap
            horizontalAlignment: Text.AlignHCenter
            Accessible.ignored: true
        }

        Item {
            id: end

            anchors.verticalCenter: parent.verticalCenter
            anchors.right: parent.right
            width: 24
            height: 24
            visible: root.busy || root.iconName !== ""

            Icon {
                anchors.centerIn: parent
                visible: !root.busy
                glyph: root.iconName !== "" ? root.iconName : "add"
                color: root.ink
            }

            Spinner {
                anchors.centerIn: parent
                visible: root.busy
                color: root.ink
            }
        }
    }

    background: Rectangle {
        radius: 24
        color: !root.usable && root.kind === ActionButton.Cancel ? "transparent"
            : !root.usable ? (root.raised ? Theme.optionHover : Theme.edge)
            : root.kind === ActionButton.Main ? (root.hovered ? Theme.hatYellowDark : Theme.hatYellow)
            : root.kind === ActionButton.Destructive ? (root.hovered ? Theme.nosePinkDark : Theme.nosePink)
            : root.kind === ActionButton.Secondary ? (root.hovered ? Theme.menuEdge : root.raised ? Theme.optionHover : Theme.edge)
            : root.hovered ? Theme.menuPanel : "transparent"
        border.width: root.outlined ? 1 : 0
        border.color: root.kind === ActionButton.OutlinedDanger ? Theme.nosePink : Theme.controlOutline

        FocusRing {
            visible: root.visualFocus
            innerRadius: Math.min(parent.radius, parent.height / 2)
        }
    }
}

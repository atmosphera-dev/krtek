// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts
import Krtek.Ui

// Who is logged in, and for how long, or the way to log in. A long name gives way to the time.
BaseButton {
    id: root

    required property var account

    enabled: account.enabled
    text: account.name
    description: account.description
    implicitWidth: implicitContentWidth + leftPadding + rightPadding
    implicitHeight: 36
    leftPadding: 11
    rightPadding: 13
    opacity: enabled ? 1 : Theme.dimmed

    background: Rectangle {
        radius: height / 2
        color: root.hovered ? Theme.edge : Theme.panel
        border.color: Theme.edge

        FocusRing {
            visible: root.visualFocus
            gap: 2
            innerRadius: parent.height / 2
        }
    }

    contentItem: RowLayout {
        spacing: Theme.accountGap

        Icon {
            glyph: "account-circle"
            size: 18
        }

        LineText {
            Layout.fillWidth: true
            Layout.minimumWidth: 0
            look: Theme.account
            text: root.account.showsLogIn ? root.account.name : root.account.deviceName
            color: root.account.showsLogIn ? Theme.ink : Theme.value
            visible: text !== ""
            Accessible.ignored: true
        }

        Rectangle {
            Layout.preferredWidth: 1
            Layout.preferredHeight: 18
            visible: root.account.deviceName !== "" && root.account.timeLeft !== ""
            color: Theme.edge
        }

        UiText {
            look: Theme.account
            text: root.account.timeLeft
            color: root.account.outOfTime ? Theme.nosePink : Theme.ink
            visible: text !== ""
            Accessible.ignored: true
        }
    }
}

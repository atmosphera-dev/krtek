// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts
import Krtek.Ui

PageFrame {
    id: root

    required property UpdateController controller

    title: Tr.now.text("app-upgrade-view", "Update available")

    // As high as its lines, although the letters of this size need a little more.
    UiText {
        Layout.fillWidth: true
        Layout.preferredHeight: lineCount * look.lineHeight
        look: Theme.bigTitle
        text: root.title
        wrapMode: Text.Wrap
        Accessible.role: Accessible.Heading
        Accessible.name: text
    }

    ColumnLayout {
        visible: !root.controller.state.hasUpdate
        spacing: 0

        Icon {
            Layout.alignment: Qt.AlignHCenter
            Layout.topMargin: 8
            Layout.bottomMargin: 16
            glyph: "positive"
            size: 48
        }

        UiText {
            Layout.fillWidth: true
            Layout.bottomMargin: 4
            look: Theme.title
            text: Tr.now.text("app-upgrade-view", "You are using the latest version")
            wrapMode: Text.Wrap
            horizontalAlignment: Text.AlignHCenter
            Accessible.role: Accessible.StaticText
            Accessible.name: text
        }

        Note {
            text: root.controller.state.versionText
            horizontalAlignment: Text.AlignHCenter
            Accessible.role: Accessible.StaticText
            Accessible.name: text
        }
    }

    ColumnLayout {
        visible: root.controller.state.hasUpdate
        spacing: 8

        UiText {
            Layout.fillWidth: true
            look: Theme.pageTitle
            text: root.controller.state.versionText
            wrapMode: Text.Wrap
            Accessible.role: Accessible.Heading
            Accessible.name: text
        }

        BulletList {
            look: Theme.text
            spacing: 16
            texts: root.controller.state.changes
        }

        Note {
            visible: root.controller.state.changes.length === 0
            text: Tr.now.text("app-upgrade-view", "No updates or changes were made in this release for this platform.")
        }
    }

    // It leads to the packages, because the app can't install them itself (X-12).
    footer: ActionButton {
        // From the edges of the column, and not from those of the page.
        Layout.leftMargin: 24 - Theme.pageLeft
        Layout.rightMargin: 24 - Theme.pageRight
        Layout.bottomMargin: 24
        iconName: enabled ? "icon-external" : ""
        text: Tr.now.text("app-upgrade-view", "Download & install")
        description: enabled ? Tr.now.text("accessibility", "Opens externally") : ""
        enabled: root.controller.state.hasUpdate
        onClicked: root.controller.openReleases()
    }
}

// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts
import Krtek.Ui

PageFrame {
    id: root

    required property AppInfoController controller

    title: Tr.now.text("app-info-view", "App info")

    SettingRows {
        gap: -1

        ActionRow {
            title: Tr.now.text("app-info-view", "What’s new")
            wraps: true
            opensPage: true
            onClicked: root.controller.openChanges()
        }

        VersionRow {
            title: Tr.now.text("app-info-view", "Version")
            version: root.controller.state.version
            problem: root.controller.state.versionProblem
        }

        Note {
            Layout.leftMargin: 16
            Layout.rightMargin: 16
            Layout.topMargin: 5
            visible: text !== ""
            text: root.controller.state.versionProblem
            Accessible.ignored: true
        }

        ActionRow {
            title: Tr.now.text("support-view", "Report a problem")
            wraps: true
            opensPage: true
            onClicked: root.controller.openReport()
        }
    }

    // An update is last, so that nothing moves when one is found.
    SettingRows {
        gap: 4

        SwitchRow {
            title: Tr.now.text("app-info-view", "Beta program")
            wraps: true
            description: betaHelp.text
            on: root.controller.state.joinsBeta
            enabled: root.controller.state.canJoinBeta
            onChangeRequested: on => root.controller.setJoinsBeta(on)
        }

        Note {
            id: betaHelp

            Layout.leftMargin: 16
            Layout.rightMargin: 16
            text: root.controller.state.betaHelp
            Accessible.ignored: true
        }

        ActionRow {
            Layout.topMargin: 11
            visible: root.controller.state.update !== ""
            title: Tr.now.text("app-info-view", "Update available")
            wraps: true
            subtitle: root.controller.state.update
            description: subtitle + ", " + Tr.now.text("accessibility", "Opens externally")
            iconGap: 8
            dotted: true
            opensBrowser: true
            browserIcon: "icon-external"
            onClicked: root.controller.openUpdate()
        }
    }
}

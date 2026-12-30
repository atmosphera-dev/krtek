// SPDX-License-Identifier: GPL-3.0-or-later
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import Krtek.Ui

PageFrame {
    id: root

    required property ApiAccessController controller

    title: Tr.now.text("navigation-bar", "API access")

    actions: InfoButton {
        subject: "code"
        color: Theme.value
        hoverColor: Theme.ink
        texts: [
            Tr.now.text("api-access-methods-view", "The app needs to communicate with a Mullvad API server to log you in, fetch server lists, and other critical operations."),
            Tr.now.text("api-access-methods-view", "On some networks, where various types of censorship are being used, the API servers might not be directly reachable."),
            Tr.now.text("api-access-methods-view", "This feature allows you to circumvent that censorship by adding custom ways to access the API via proxies and similar methods.")
        ]
    }

    Note {
        text: Tr.now.text("api-access-methods-view", "Manage and add custom methods to access the Mullvad API.")
    }

    Group {
        Repeater {
            model: root.controller.methods

            AccessMethodRow {
                required property string key

                required name
                required status
                required isTesting
                required hasResult
                required isReachable
                required isInUse
                required isOn
                required isOwn
                required help
                required helpIcon
                required hasDnsWarning
                onTurned: on => root.controller.setOn(key, on)
                onUseRequested: root.controller.use(key)
                onTestRequested: root.controller.test(key)
                onEditRequested: root.controller.edit(key)
                onDeleteRequested: root.controller.askToDelete(key)
            }
        }
    }

    ActionButton {
        Layout.topMargin: 8
        text: Tr.now.text("", "Add")
        onClicked: root.controller.add()
    }

    ConfirmDialog {
        shown: root.controller.asks
        title: ""
        name: root.controller.question
        iconName: "icon-alert-circle"
        iconColor: Theme.nosePink
        cancelText: Tr.now.text("", "Cancel")
        confirmText: Tr.now.text("", "Delete")
        destructive: true
        onCancelRequested: root.controller.keep()
        onConfirmed: root.controller.confirmDeletion()

        BodyText {
            look: Theme.title
            text: root.controller.question
        }

        DialogText {
            visible: root.controller.deletesInUse
            text: Tr.now.text("api-access-methods-view", "The in use API access method will change.")
        }
    }
}

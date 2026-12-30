// SPDX-License-Identifier: GPL-3.0-or-later
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import Krtek.Ui

// The switch "Use custom DNS server" with the list of servers.
ColumnLayout {
    id: root

    required property VpnSettingsController controller
    required property string title

    // From the field for a new address the user can go to the switch and to "Add a server".
    readonly property bool addingHere: newAddress.activeFocus || turnOn.activeFocus || add.activeFocus

    // For the setting that the user has been taken to.
    function takeFocus() {
        turnOn.takeFocus();
    }

    function flash() {
        turnOn.flash();
    }

    function leaveIfElsewhere() {
        if (addingHere || !controller.addsAddress || controller.asksForPrivateAddress)
            return;
        // The focus stays where the user has gone.
        returnsFocus = false;
        controller.leaveAddress();
    }

    // The field was closed from inside. What is there instead gets the focus.
    property bool returnsFocus: false

    function focusRest() {
        if (controller.addsAddress || !returnsFocus)
            return;
        returnsFocus = false;
        (controller.showsAddresses ? add : turnOn).forceActiveFocus(Qt.TabFocusReason);
    }

    Layout.fillWidth: true
    spacing: 4
    // On its way from one to the other the focus is nowhere.
    onAddingHereChanged: Qt.callLater(leaveIfElsewhere)

    ColumnLayout {
        id: rows

        spacing: 0

        SwitchRow {
            id: turnOn

            title: root.title
            wraps: true
            description: help.spokenText
            on: root.controller.customDns
            enabled: root.controller.canUseCustomDns
            onChangeRequested: on => root.controller.setCustomDns(on)
        }

        FoldingRows {
            expanded: root.controller.showsAddresses

            Repeater {
                id: addresses

                model: root.controller.addresses
                onItemRemoved: (index, item) => {
                    if (item.activeFocus)
                        (index > 0 ? add : turnOn).forceActiveFocus(Qt.TabFocusReason);
                }

                EntryRow {
                    required property int index
                    required property string address
                    required property bool isEdited
                    required property bool isInvalid

                    text: address
                    open: isEdited
                    invalid: isInvalid
                    placeholder: Tr.now.text("vpn-settings-view", "Enter IP")
                    buttonText: Tr.now.text("accessibility", "Remove item")
                    onClicked: root.controller.editAddress(index)
                    onButtonPressed: root.controller.removeAddress(index)
                    onTyped: root.controller.typeAddress()
                    onSubmitted: text => root.controller.saveAddress(text)
                    onCloseRequested: root.controller.leaveAddress()
                    onActiveFocusChanged: {
                        if (!activeFocus && isEdited)
                            root.controller.leaveAddress();
                    }
                }
            }

            EntryRow {
                id: newAddress

                visible: root.controller.addsAddress
                open: root.controller.addsAddress
                invalid: root.controller.newAddressIsInvalid
                placeholder: Tr.now.text("vpn-settings-view", "Enter IP")
                onTyped: root.controller.typeAddress()
                onSubmitted: text => {
                    root.returnsFocus = true;
                    root.controller.saveAddress(text);
                }
                onCloseRequested: {
                    root.returnsFocus = true;
                    root.controller.leaveAddress();
                }
                onOpenChanged: Qt.callLater(root.focusRest)
            }

            EntryRow {
                id: add

                text: Tr.now.text("vpn-settings-view", "Add a server")
                buttonIcon: "icon-add-circle"
                onClicked: root.controller.addAddress()
            }
        }
    }

    RowPlaces {
        container: rows
        outlined: true
    }

    SteadyText {
        id: help

        Layout.leftMargin: 16
        Layout.rightMargin: 16
        marked: true
        shown: root.controller.canUseCustomDns ? 0 : 1
        texts: [
            Tr.now.styled("vpn-settings-view", "Enable to add at least one DNS server."),
            Tr.now.styled("vpn-settings-view", "Disable all <b>DNS content blockers</b> above to activate this setting.")
        ]
    }

    ConfirmDialog {
        slim: true
        shown: root.controller.asksForPrivateAddress
        title: ""
        name: text
        iconName: "icon-alert-circle"
        text: Tr.now.text("vpn-settings-view", "The DNS server you want to add is a private IP. You must ensure that your network interfaces are configured to use it.")
        cancelText: Tr.now.text("", "Back")
        confirmText: Tr.now.text("vpn-settings-view", "Add anyway")
        destructive: true
        onCancelRequested: root.controller.refusePrivateAddress()
        onConfirmed: root.controller.usePrivateAddress()
    }
}

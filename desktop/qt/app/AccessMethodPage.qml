// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts
import Krtek.Ui

PageFrame {
    id: root

    required property AccessMethodController controller

    title: controller.isNew ? Tr.now.text("api-access-methods-view", "Add method") : Tr.now.text("api-access-methods-view", "Edit method")
    locked: controller.isSaving

    BodyText {
        visible: root.controller.isGone
        text: Tr.now.text("api-access-methods-view", "Failed to open method")
    }

    ColumnLayout {
        Layout.bottomMargin: 16
        visible: !root.controller.isGone
        spacing: 16

        Note {
            text: root.controller.isNew ? Tr.now.text("api-access-methods-view", "Adding a new API access method also tests it.") : Tr.now.text("api-access-methods-view", "Editing an API access method also tests it.")
        }

        FormGroup {
            FieldRow {
                title: Tr.now.text("", "Name")
                value: root.controller.fields.name
                placeholder: Tr.now.text("api-access-methods-view", "Enter name")
                problemText: root.controller.nameProblem
                onEdited: value => root.controller.type(Proxies.Name, value)
            }
        }

        FormGroup {
            SelectRow {
                title: Tr.now.text("", "Type")
                value: root.controller.fields.type
                options: root.controller.types
                onChosen: value => root.controller.setType(value)
            }
        }

        FormGroup {
            visible: root.controller.fields.type === Proxies.Socks5Local
            title: Tr.now.text("api-access-methods-view", "Local SOCKS5 server")
            helpIcon: "tune"
            help: [Tr.now.text("api-access-methods-view", "The TCP port where your local SOCKS5 server is listening.")]

            FieldRow {
                title: Tr.now.text("", "Port")
                value: root.controller.fields.localPort
                placeholder: Tr.now.text("api-access-methods-view", "Enter port")
                problemText: root.controller.localPortProblem
                onEdited: value => root.controller.type(Proxies.LocalPort, value)
            }
        }

        FormGroup {
            title: root.controller.fields.type === Proxies.Shadowsocks ? Tr.now.text("api-access-methods-view", "Server details") : Tr.now.text("api-access-methods-view", "Remote Server")
            helpIcon: "storage"
            help: root.controller.fields.type !== Proxies.Socks5Local ? [] : [
                Tr.now.text("api-access-methods-view", "The app needs the remote server details, where your local SOCKS5 server will forward your traffic."),
                Tr.now.text("api-access-methods-view", "This is needed so our app can allow that traffic in the firewall.")
            ]

            FieldRow {
                title: Tr.now.text("api-access-methods-view", "Server")
                value: root.controller.fields.address
                placeholder: Tr.now.text("api-access-methods-view", "Enter IP")
                problemText: root.controller.addressProblem
                onEdited: value => root.controller.type(Proxies.Address, value)
            }

            FieldRow {
                title: Tr.now.text("", "Port")
                value: root.controller.fields.port
                placeholder: Tr.now.text("api-access-methods-view", "Enter port")
                problemText: root.controller.portProblem
                onEdited: value => root.controller.type(Proxies.Port, value)
            }

            SwitchFormRow {
                visible: root.controller.fields.type === Proxies.Socks5Remote
                title: Tr.now.text("api-access-methods-view", "Authentication")
                on: root.controller.fields.hasLogin
                onChangeRequested: on => root.controller.setHasLogin(on)
            }

            FieldRow {
                visible: root.controller.fields.type === Proxies.Socks5Remote && root.controller.fields.hasLogin
                title: Tr.now.text("", "Username")
                value: root.controller.fields.username
                placeholder: Tr.now.text("", "Required")
                onEdited: value => root.controller.type(Proxies.Username, value)
            }

            FieldRow {
                visible: root.controller.fields.type === Proxies.Shadowsocks || (root.controller.fields.type === Proxies.Socks5Remote && root.controller.fields.hasLogin)
                title: Tr.now.text("", "Password")
                value: root.controller.fields.password
                placeholder: root.controller.fields.type === Proxies.Shadowsocks ? Tr.now.text("", "Optional") : Tr.now.text("", "Required")
                onEdited: value => root.controller.type(Proxies.Password, value)
            }

            SelectRow {
                visible: root.controller.fields.type === Proxies.Shadowsocks
                title: Tr.now.text("", "Cipher")
                opensAbove: true
                value: root.controller.fields.cipher
                options: root.controller.ciphers
                onChosen: value => root.controller.setCipher(value)
            }

            RadioFormRow {
                visible: root.controller.fields.type === Proxies.Socks5Local
                title: Tr.now.text("api-access-methods-view", "Transport protocol")
                value: root.controller.fields.knowsProtocol ? root.controller.fields.usesUdp : null
                options: root.controller.protocols
                onChosen: value => root.controller.setUsesUdp(value)
            }
        }
    }

    footer: EditorFooter {
        visible: !root.controller.isGone
        cancelText: Tr.now.text("", "Cancel")
        saveText: root.controller.isNew ? Tr.now.text("", "Add") : Tr.now.text("", "Save")
        errorText: root.controller.errorText
        errorTexts: root.controller.problems
        // The button that was pressed keeps the focus and its look. It does nothing until the end.
        canSave: root.controller.canSave || root.controller.isSaving
        onCancelRequested: root.controller.cancel()
        onSaveRequested: root.controller.save()
    }

    AccessTestDialog {
        controller: root.controller
    }

    DiscardQuestion {
        question: root.controller.question
    }
}

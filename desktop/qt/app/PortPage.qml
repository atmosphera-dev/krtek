// SPDX-License-Identifier: GPL-3.0-or-later
pragma ComponentBehavior: Bound

import QtQuick
import Krtek.Ui

// The port of a way around censorship.
PageFrame {
    id: root

    required property PortController controller

    title: controller.state.title

    OptionStack {
        title: Tr.now.text("wireguard-settings-view", "Port")
        footer: root.controller.state.footer

        headerActions: InfoButton {
            visible: texts.length > 0
            texts: root.controller.state.help
            subject: root.controller.state.helpIcon
        }

        Repeater {
            model: root.controller.state.ports

            OptionRow {
                required property int modelData

                text: modelData === 0 ? Tr.now.text("", "Automatic") : modelData
                selected: root.controller.state.otherPort === "" && modelData === root.controller.state.port
                onClicked: root.controller.choose(modelData)
            }
        }

        InputOptionRow {
            function isValid(text: string): bool {
                // Reading the state asks again when the ranges have changed.
                return root.controller.state.takesOthers && root.controller.isPort(text);
            }

            function cleaned(text: string): string {
                return root.controller.digitsOf(text);
            }

            visible: root.controller.state.takesOthers
            text: Tr.now.text("", "Custom")
            value: root.controller.state.otherPort
            selected: value !== ""
            placeholder: root.controller.state.placeholder
            hint: root.controller.state.footer
            onChosen: value => root.controller.chooseOther(value)
        }
    }
}

// SPDX-License-Identifier: GPL-3.0-or-later
pragma ComponentBehavior: Bound

import QtQuick
import Krtek.Ui

PageFrame {
    id: root

    required property AntiCensorshipController controller

    title: Tr.now.text("anti-censorship-view", "Anti-censorship")
    places: ({ "obfuscation-setting": methods })

    Note {
        text: Tr.now.text("anti-censorship-view", "These methods may be useful in situations where you are blocked from reaching Mullvad. When \"Automatic\" is selected, the app will attempt all methods until one works.")
        Accessible.role: Accessible.StaticText
        Accessible.name: text
    }

    Note {
        look: Theme.strongText
        text: Tr.now.text("anti-censorship-view", "Please note that these methods do not improve performance, and may increase system utilization and battery consumption.")
        Accessible.role: Accessible.StaticText
        Accessible.name: text
    }

    OptionStack {
        id: methods

        title: Tr.now.text("anti-censorship-view", "Method")

        Repeater {
            model: root.controller.methods

            SplitOptionRow {
                required property int index
                required property string title
                required property string port
                required property bool isChosen
                required property string help

                required openText
                text: title
                subtitle: port
                description: help
                selected: isChosen
                onChosen: root.controller.choose(index)
                onOpenRequested: root.controller.openPage(index)
            }
        }
    }
}

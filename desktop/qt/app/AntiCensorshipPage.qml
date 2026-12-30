// SPDX-License-Identifier: GPL-3.0-or-later
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import Krtek.Ui

PageFrame {
    id: root

    required property AntiCensorshipController controller

    title: Tr.now.text("anti-censorship-view", "Anti-censorship")
    places: ({ "obfuscation-setting": methods })

    ColumnLayout {
        spacing: 4

        UiText {
            readonly property string purpose: Tr.now.text("anti-censorship-view", "These methods may be useful in situations where you are blocked from reaching Mullvad. When \"Automatic\" is selected, the app will attempt all methods until one works.")

            Layout.fillWidth: true
            wrapMode: Text.Wrap
            textFormat: Text.StyledText
            text: Tr.now.boldLead(purpose)
            Accessible.name: purpose
        }

        Rectangle {
            Layout.fillWidth: true
            implicitHeight: 1
            color: Theme.menuEdge
        }

        IconLine {
            Layout.topMargin: 2
            Layout.bottomMargin: 5
            glyph: "error"

            UiText {
                Layout.fillWidth: true
                wrapMode: Text.Wrap
                text: Tr.now.text("anti-censorship-view", "Please note that these methods do not improve performance, and may increase system utilization and battery consumption.")
            }
        }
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

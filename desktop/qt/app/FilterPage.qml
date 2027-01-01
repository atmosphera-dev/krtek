// SPDX-License-Identifier: GPL-3.0-or-later
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import Krtek.Ui

PageFrame {
    id: root

    required property FilterController controller

    title: Tr.now.text("filter-nav", "Filter")

    ColumnLayout {
        spacing: 8

        ExpandableSection {
            title: Tr.now.text("filter-view", "Ownership")
            holdsOptions: true
            expanded: root.controller.showsOwnership
            onExpandRequested: expanded => root.controller.showOwnership(expanded)

            Repeater {
                // In the order of `relays::Ownership`.
                model: [
                    Tr.now.text("", "Any"),
                    Tr.now.text("filter-view", "Mullvad owned only"),
                    Tr.now.text("filter-view", "Rented only")
                ]

                OptionRow {
                    required property int index
                    required property string modelData

                    text: modelData
                    selected: index === root.controller.ownership
                    onClicked: root.controller.setOwnership(index)
                }
            }
        }

        ExpandableSection {
            title: Tr.now.text("filter-view", "Providers")
            holdsOptions: true
            expanded: root.controller.showsProviders
            onExpandRequested: expanded => root.controller.showProviders(expanded)

            Repeater {
                model: root.controller.providers

                CheckOptionRow {
                    required property string key
                    required property string name
                    required property bool isOn

                    text: name
                    on: isOn
                    onChangeRequested: root.controller.toggle(key)
                }
            }
        }
    }

    footer: PageButtons {
        ActionButton {
            kind: ActionButton.Main
            text: root.controller.canApply ? Tr.now.text("", "Apply") : Tr.now.text("", "No matching servers found")
            enabled: root.controller.canApply
            onClicked: root.controller.apply()
        }
    }
}

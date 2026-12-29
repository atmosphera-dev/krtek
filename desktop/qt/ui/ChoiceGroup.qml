// SPDX-License-Identifier: GPL-3.0-or-later
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts

// Rows to pick one from, with a check mark on the one that is chosen. Like the radio buttons of a browser:
// the arrow keys choose right away. `choices` is a list of { value, title, help }.
Group {
    id: root

    // For screen readers.
    required property string label
    required property var choices
    property var value

    signal chosen(value: var)

    Accessible.name: label
    Keys.onPressed: event => event.accepted = roving.press(event.key)

    RovingFocus {
        id: roving

        container: root
        wraps: true
        onMoved: row => (row as BaseRow).click()
    }

    Repeater {
        model: root.choices

        BaseRow {
            id: choice

            required property var modelData
            readonly property bool selected: modelData.value === root.value

            text: modelData.title
            description: modelData.help ?? ""
            implicitHeight: Math.max(Theme.rowHeight, implicitContentHeight + topPadding + bottomPadding)
            verticalSpace: 6
            RovingStop.selected: selected
            holdsState: true
            checked: selected
            Accessible.role: Accessible.RadioButton
            onClicked: {
                if (!selected)
                    root.chosen(modelData.value);
            }
            // See SwitchRow.
            Accessible.onToggleAction: click()

            contentItem: RowLayout {
                spacing: 10
                opacity: choice.enabled ? 1 : Theme.dimmed

                CheckSlot { checked: choice.selected }

                RowTexts {
                    Layout.fillWidth: true
                    title: choice.text
                    titleColor: choice.selected ? Theme.hatYellow : Theme.ink
                    subtitle: choice.description
                    wraps: true
                }
            }
        }
    }
}

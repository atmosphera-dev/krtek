// SPDX-License-Identifier: GPL-3.0-or-later
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts

// A few short choices next to each other in a form. `options` is a list of { value, text }. The arrow keys
// choose right away.
FormRow {
    id: root

    required property var options
    property var value

    signal chosen(value: var)

    focused: buttons.activeFocus

    Item {
        Layout.fillWidth: true
    }

    FocusScope {
        id: buttons

        implicitWidth: line.implicitWidth
        implicitHeight: line.implicitHeight
        Accessible.role: Accessible.Grouping
        Accessible.name: root.title
        Keys.onLeftPressed: event => event.accepted = roving.press(Qt.Key_Up)
        Keys.onRightPressed: event => event.accepted = roving.press(Qt.Key_Down)
        Keys.onPressed: event => event.accepted = roving.press(event.key)

        RovingFocus {
            id: roving

            container: line
            wraps: true
            onMoved: button => (button as BaseButton).click()
        }

        RowLayout {
            id: line

            spacing: 16

            Repeater {
                model: root.options

                BaseButton {
                    id: option

                    required property var modelData
                    readonly property bool selected: modelData.value === root.value

                    text: modelData.text
                    implicitWidth: implicitContentWidth
                    implicitHeight: implicitContentHeight
                    padding: 0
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
                        spacing: 8

                        Rectangle {
                            implicitWidth: 14
                            implicitHeight: 14
                            // The space of a browser's button, which has its edge outside of it.
                            Layout.rightMargin: -2
                            radius: 7
                            color: "transparent"
                            border.color: Theme.ink

                            Rectangle {
                                anchors.centerIn: parent
                                visible: option.selected
                                width: 8
                                height: 8
                                radius: 4
                                color: Theme.ink
                            }
                        }

                        UiText {
                            text: option.text
                            Accessible.ignored: true
                        }
                    }

                    background: null
                }
            }
        }
    }
}

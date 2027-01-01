// SPDX-License-Identifier: GPL-3.0-or-later
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import QtQuick.Templates as T

// One of several options. `options` is a list of { value, text, help }. It shows the one with `value`.
BaseButton {
    id: root

    // For screen readers.
    required property string label
    required property var options
    property var value
    property string placeholder: ""
    property bool invalid: false

    readonly property int selected: choice.selected
    readonly property bool open: choice.open

    signal chosen(value: var)

    Layout.fillWidth: true
    implicitWidth: implicitContentWidth + leftPadding + rightPadding
    implicitHeight: 56
    horizontalPadding: 17
    opacity: enabled ? 1 : Theme.dimmed
    text: label
    description: shown.text
    Accessible.role: Accessible.ComboBox
    onClicked: choice.open ? choice.close() : choice.show()
    onActiveFocusChanged: {
        if (!activeFocus)
            choice.close();
    }
    onEnabledChanged: {
        if (!enabled)
            choice.close();
    }

    // Enter chooses while the menu is open.
    function pressEnter(event: KeyEvent) {
        event.accepted = choice.press(event.key, event.isAutoRepeat);
    }

    Keys.priority: Keys.BeforeItem
    Keys.onPressed: event => event.accepted = choice.press(event.key, event.isAutoRepeat)
    // The menu has done what it has to when the key goes down.
    Keys.onReleased: event => event.accepted = event.key === Qt.Key_Space

    DropdownState {
        id: choice

        options: root.options
        value: root.value
        window: root.Window.window
        onChosen: value => root.chosen(value)
        onMoved: index => list.showHighlighted()
        onChanged: {
            if (open && !menu.opened) {
                menu.findPlace();
                menu.open();
                // It may still be where it was scrolled to the last time.
                list.showHighlighted();
            } else if (!open) {
                menu.close();
            }
        }
    }

    contentItem: RowLayout {
        spacing: 12

        LineText {
            id: shown

            Layout.fillWidth: true
            look: Theme.body
            text: root.selected >= 0 ? root.options[root.selected].text : root.placeholder
            color: root.selected >= 0 ? Theme.ink : Theme.value
            Accessible.ignored: true
        }

        Icon {
            glyph: root.open ? "keyboard-arrow-up" : "keyboard-arrow-down"
            color: root.open ? Theme.hatYellow : Theme.chevron
        }
    }

    background: Rectangle {
        radius: Theme.radius
        color: root.hovered ? Theme.menuPanel : Theme.panel
        border.width: root.open ? 2 : 1
        border.color: root.open ? Theme.hatYellow : root.invalid ? Theme.nosePink : Theme.edge

        FocusRing {
            visible: root.visualFocus && !root.open
            innerRadius: parent.radius
        }
    }

    // It has no focus, and closes when the dropdown loses its own.
    MenuCard {
        id: menu

        width: root.width
        padding: 1
        verticalPadding: 5
        closePolicy: T.Popup.NoAutoClose

        contentItem: ListView {
            id: list

            implicitHeight: contentHeight
            clip: contentHeight > height
            boundsBehavior: Flickable.StopAtBounds
            // How high the options are, and how much of them can be seen, is only known once it is open.
            onHeightChanged: Qt.callLater(showHighlighted)
            onContentHeightChanged: Qt.callLater(showHighlighted)

            function showHighlighted() {
                positionViewAtIndex(choice.highlighted, ListView.Contain);
            }

            // All options are there, so that the height is known before it opens.
            cacheBuffer: 10000
            model: root.options
            Accessible.role: Accessible.List
            Accessible.name: root.label

            delegate: Rectangle {
                id: option

                required property int index
                required property var modelData
                readonly property bool isSelected: index === root.selected

                width: list.width
                implicitHeight: line.implicitHeight + 18
                color: index === choice.highlighted ? Theme.menuEdge : "transparent"
                Accessible.role: Accessible.ListItem
                Accessible.name: modelData.text
                Accessible.description: modelData.help ?? ""
                Accessible.selectable: true
                Accessible.selected: isSelected
                Accessible.focusable: true
                Accessible.focused: index === choice.highlighted
                Accessible.onPressAction: choice.select(index)

                RowLayout {
                    id: line

                    anchors.left: parent.left
                    anchors.right: parent.right
                    anchors.verticalCenter: parent.verticalCenter
                    anchors.leftMargin: 16
                    anchors.rightMargin: 16
                    spacing: 12

                    RowTexts {
                        Layout.fillWidth: true
                        title: option.modelData.text
                        subtitle: option.modelData.help ?? ""
                        wraps: true
                    }

                    CheckSlot { checked: option.isSelected }
                }

                HoverHandler {
                    onPointChanged: choice.pointAt(option.index)
                }

                TapHandler {
                    onTapped: choice.select(option.index)
                }
            }
        }
    }
}

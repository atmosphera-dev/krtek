// SPDX-License-Identifier: GPL-3.0-or-later
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import QtQuick.Templates as T

// One of several options in a form. `options` is a list of { value, text }. The keys choose without opening
// the list, as `SelectState` says.
FormRow {
    id: root

    required property var options
    property var value
    // For the last row, where there is more room above.
    property bool opensAbove: false

    readonly property alias menu: menu

    signal chosen(value: var)

    function focusButton() {
        button.forceActiveFocus(Qt.TabFocusReason);
    }

    focused: button.activeFocus
    onPressed: button.forceActiveFocus(Qt.MouseFocusReason)

    SelectState {
        id: choice

        options: root.options
        value: root.value
        onChosen: value => root.chosen(value)
    }

    BaseButton {
        id: button

        Layout.fillWidth: true
        implicitWidth: implicitContentWidth
        implicitHeight: 40
        padding: 0
        text: root.title
        description: choice.text
        Accessible.role: Accessible.ComboBox
        onClicked: menu.opened ? menu.close() : menu.openHere()
        onActiveFocusChanged: {
            if (!activeFocus)
                menu.close();
        }
        // Enter does nothing, and letters search.
        function pressEnter(event: KeyEvent) {
            event.accepted = false;
        }
        Keys.priority: Keys.BeforeItem
        Keys.onPressed: event => event.accepted = choice.press(event.key, event.text)
        Keys.onEscapePressed: event => {
            event.accepted = menu.opened;
            menu.close();
        }

        contentItem: RowLayout {
            spacing: 6

            LineText {
                Layout.fillWidth: true
                horizontalAlignment: Text.AlignRight
                look: Theme.body
                text: choice.text
                Accessible.ignored: true
            }

            Icon {
                glyph: "icon-chevron-down"
                color: Theme.value
            }
        }

        background: null

        // It has no focus, and closes when the row loses its own.
        MenuCard {
            id: menu

            function openHere() {
                findPlace();
                open();
                list.positionViewAtIndex(choice.selected, ListView.Contain);
            }

            gap: 4
            prefersAbove: root.opensAbove
            mostHeight: 250
            shadowOpacity: 0
            x: parent.width + 1 - width
            horizontalPadding: 1
            verticalPadding: 9
            closePolicy: T.Popup.CloseOnPressOutsideParent

            contentItem: ListView {
                id: list

                implicitWidth: contentItem.childrenRect.width
                implicitHeight: contentHeight
                clip: contentHeight > height
                boundsBehavior: Flickable.StopAtBounds
                // All options are there, so that the size is known before it opens.
                cacheBuffer: 10000
                model: root.options
                Accessible.role: Accessible.List
                Accessible.name: root.title

                delegate: Rectangle {
                    id: option

                    required property int index
                    required property var modelData
                    readonly property bool isSelected: index === choice.selected

                    implicitWidth: line.implicitWidth + line.anchors.leftMargin + 16
                    implicitHeight: line.implicitHeight + 18
                    color: "transparent"
                    Accessible.role: Accessible.ListItem
                    Accessible.name: modelData.text
                    Accessible.selectable: true
                    Accessible.selected: isSelected
                    Accessible.onPressAction: choose()

                    function choose() {
                        choice.select(index);
                        menu.close();
                    }

                    Rectangle {
                        width: list.width
                        height: parent.height
                        visible: pointer.hovered
                        color: Theme.edge
                    }

                    RowLayout {
                        id: line

                        anchors.verticalCenter: parent.verticalCenter
                        anchors.left: parent.left
                        anchors.leftMargin: option.isSelected ? 12 : 44
                        spacing: 8

                        Icon {
                            visible: option.isSelected
                            glyph: "icon-checkmark"
                            color: Theme.hatYellow
                        }

                        UiText {
                            look: Theme.body
                            text: option.modelData.text
                            Accessible.ignored: true
                        }
                    }

                    HoverHandler {
                        id: pointer
                    }

                    TapHandler {
                        onTapped: option.choose()
                    }
                }
            }
        }
    }
}

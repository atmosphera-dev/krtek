// SPDX-License-Identifier: GPL-3.0-or-later
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import Krtek.Ui

// A row of "Select location": the title of a section, a note, or a place to choose.
FocusScope {
    id: root

    required property int index
    required property string key
    required property int kind
    required property string text
    required property string detail
    required property int gapAbove
    required property int level
    required property bool canAdd
    required property bool isFirst
    required property bool isLast
    required property bool isChosen
    required property bool isUsable
    required property bool isBusy
    required property bool unfolds
    required property bool canUnfold
    required property bool isOpen
    required property int menu
    // While what it is in unfolds or folds: how much of its height is there, and how visible it is.
    required property bool isMoving
    required property double shownPart
    property double visiblePart: 1
    required property string chooseName
    required property string menuName
    required property string unfoldName

    signal addRequested
    signal chosen
    signal menuRequested(button: Item, byKeyboard: bool)
    signal unfoldRequested(isOpen: bool)

    implicitHeight: (gapAbove + content.implicitHeight) * shownPart
    clip: shownPart < 1
    opacity: isMoving ? visiblePart : 1
    RowPlace.first: isFirst
    RowPlace.last: isLast

    Loader {
        id: content

        y: root.gapAbove
        x: Theme.pageLeft
        width: root.width - Theme.pageLeft - Theme.pageRight
        focus: true
        sourceComponent: root.kind === Locations.Place ? place : root.kind === Locations.Title ? title : root.kind === Locations.Note ? note : nothingFound
    }

    Component {
        id: title

        RowLayout {
            spacing: 8

            UiText {
                look: Theme.strongText
                text: root.text
                Accessible.role: Accessible.Heading
                Accessible.name: text
            }

            Rectangle {
                Layout.fillWidth: true
                implicitHeight: 1
                color: Theme.sectionLine
            }

            UiText {
                visible: text !== ""
                text: root.detail
                color: Theme.value
            }

            IconButton {
                visible: root.canAdd
                iconName: "icon-add"
                text: Tr.now.text("accessibility", "Add a new custom list")
                color: Theme.value
                hoverColor: Theme.ink
                onClicked: root.addRequested()
            }
        }
    }

    Component {
        id: note

        Note {
            leftPadding: 16 * root.level
            text: root.text
        }
    }

    Component {
        id: nothingFound

        ColumnLayout {
            spacing: 0

            MarkedText {
                Layout.fillWidth: true
                look: Theme.strongText
                text: root.text
                color: Theme.value
                horizontalAlignment: Text.AlignHCenter
            }

            UiText {
                Layout.fillWidth: true
                look: Theme.strongText
                text: root.detail
                color: Theme.value
                horizontalAlignment: Text.AlignHCenter
                wrapMode: Text.Wrap
            }
        }
    }

    Component {
        id: place

        RowLayout {
            // The two parts of the first row share the line between them.
            spacing: root.level > 0 ? 0 : -1

            Item {
                Layout.fillWidth: true
                implicitHeight: Math.max(Theme.rowHeight, label.implicitHeight + 12)

                RowFrame {
                    anchors.fill: parent
                    place: root.RowPlace
                    level: root.level
                    hovered: choose.hovered && choose.enabled
                    pressed: choose.down
                    continuesRight: root.unfolds
                }

                RowLayout {
                    anchors.fill: parent
                    // The button ends where the other part begins.
                    anchors.rightMargin: (more.visible ? 12 : 0) + (root.unfolds && root.level === 0 ? 1 : 0)
                    spacing: 12

                    BaseButton {
                        id: choose

                        Layout.fillWidth: true
                        Layout.fillHeight: true
                        focus: true
                        enabled: root.isUsable
                        leftPadding: 17 + 16 * root.level
                        text: root.chooseName
                        description: root.detail
                        holdsState: true
                        checked: root.isChosen
                        onClicked: root.chosen()

                        contentItem: OptionLabel {
                            id: label

                            text: root.text
                            subtitle: root.detail
                            subtitleLook: Theme.strongSmall
                            selected: root.isChosen
                            dimmed: !root.isUsable
                        }

                        background: Item {
                            FocusRing {
                                visible: choose.visualFocus
                                gap: -3
                                radius: 14
                            }
                        }
                    }

                    IconButton {
                        id: more

                        visible: root.menu !== Locations.NoMenu
                        enabled: !root.isBusy
                        // The name of the place shows already that it is off.
                        opacity: 1
                        iconName: "icon-more-horizontal"
                        text: root.menuName
                        color: Theme.value
                        hoverColor: Theme.ink
                        onClicked: root.menuRequested(more, visualFocus)
                    }
                }
            }

            BaseButton {
                id: fold

                Layout.fillHeight: true
                visible: root.unfolds
                implicitWidth: 48
                // Further inside there is a gap instead of the line.
                leftInset: root.level > 0 ? 1 : 0
                enabled: root.canUnfold
                text: root.unfoldName
                onClicked: root.unfoldRequested(!root.isOpen)

                contentItem: Item {
                    Icon {
                        anchors.right: parent.right
                        anchors.rightMargin: 12
                        anchors.verticalCenter: parent.verticalCenter
                        glyph: root.isOpen ? "icon-chevron-up" : "icon-chevron-down"
                        color: Theme.ink
                        opacity: fold.enabled ? 1 : 0.4
                    }
                }

                background: RowFrame {
                    place: root.RowPlace
                    level: root.level
                    hovered: fold.hovered && fold.enabled
                    pressed: fold.down
                    continuesLeft: true

                    FocusRing {
                        visible: fold.visualFocus
                        gap: -3
                        radius: 14
                    }
                }
            }
        }
    }
}

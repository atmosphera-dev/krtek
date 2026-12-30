// SPDX-License-Identifier: GPL-3.0-or-later
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import Krtek.Ui

Page {
    id: root

    required property SelectLocationController controller

    title: Tr.now.text("select-location-nav", "Select location")
    titleItem: bar.titleItem
    initialFocus: field

    // The page is long, and only a part of it exists. So it scrolls by itself to where it was, or to the place
    // that is chosen.
    function goTo(name: string) {
        controller.showStart();
    }

    function openMenu(row: LocationRow, button: Item, byKeyboard: bool) {
        controller.openMenu(row.key);
        const menu = row.menu === Locations.ListMenu ? listMenu : row.menu === Locations.PlaceInListMenu ? placeInListMenu : placeMenu;
        menu.openFor(button, byKeyboard);
    }

    Connections {
        target: root.controller

        function onPositionRequested(row: int, hidden: real) {
            list.goTo(row, hidden);
        }

        function onMiddleRequested(row: int) {
            list.showInMiddle(row);
        }

        function onMotionRequested(from: real, to: real) {
            motion.stop();
            motion.from = from;
            motion.to = to;
            motion.start();
        }

        function onRowsUnfolded(first: int, last: int) {
            list.showRows(first, last);
        }
    }

    NumberAnimation {
        id: motion

        target: root.controller
        property: "part"
        duration: Theme.dialogMotion
        easing.type: Easing.BezierSpline
        easing.bezierCurve: Theme.easeInOut
    }

    ColumnLayout {
        anchors.fill: parent
        spacing: 0

        TitleBar {
            id: bar

            title: root.title

            IconButton {
                id: more

                iconName: "icon-more-horizontal-circle"
                text: Tr.now.text("accessibility", "Open select location menu")
                color: Theme.value
                hoverColor: Theme.ink
                onClicked: pageMenu.openFor(more, visualFocus)
            }
        }

        ColumnLayout {
            Layout.leftMargin: Theme.pageLeft
            Layout.rightMargin: Theme.pageRight
            Layout.bottomMargin: 8
            spacing: 16

            ScopeBar {
                visible: root.controller.hasEntry
                // In the order of `Hop`.
                texts: [Tr.now.text("select-location-view", "Entry"), Tr.now.text("select-location-view", "Exit")]
                current: root.controller.hop
                onChosen: index => root.controller.showHop(index)
            }

            Flow {
                Layout.fillWidth: true
                visible: root.controller.chips.count > 0
                spacing: 8

                Item {
                    implicitWidth: filtered.implicitWidth
                    implicitHeight: chips.count > 0 ? (chips.itemAt(0) as Item).height : 0

                    UiText {
                        id: filtered

                        anchors.verticalCenter: parent.verticalCenter
                        look: Theme.strongText
                        text: Tr.now.text("select-location-view", "Filtered:")
                    }
                }

                Repeater {
                    id: chips

                    model: root.controller.chips

                    Item {
                        id: filter

                        required property string key
                        required property string text
                        required property string name
                        required property string description
                        required property bool canRemove

                        implicitWidth: chip.implicitWidth
                        implicitHeight: canRemove || (y === 0 && root.controller.hasRemovableFilter) ? removable.implicitHeight : chip.implicitHeight

                        Chip {
                            id: chip

                            anchors.verticalCenter: parent.verticalCenter
                            text: filter.text
                            name: filter.name
                            description: filter.description
                            removable: filter.canRemove
                            onClicked: root.controller.removeFilter(filter.key)
                        }
                    }
                }
            }

            // A chip with a cross is higher, and the others in its line are in the middle.
            Chip {
                id: removable

                visible: false
                removable: true
            }

            SearchField {
                id: field

                label: placeholderText
                placeholderText: Tr.now.text("", "Search locations or servers")
                clearText: Tr.now.text("", "Clear")
                onSearched: text => root.controller.search(text)
            }
        }

        LongList {
            id: list

            Layout.fillWidth: true
            Layout.fillHeight: true
            spaceAbove: 8
            spaceBelow: 20
            model: root.controller.rows
            onScrolled: (row, hidden) => root.controller.rememberPosition(row, hidden)

            delegate: LocationRow {
                id: row

                width: ListView.view.width
                visiblePart: root.controller.part
                onAddRequested: root.controller.newList(false)
                onChosen: root.controller.choose(key)
                onMenuRequested: (button, byKeyboard) => root.openMenu(row, button, byKeyboard)
                onUnfoldRequested: isOpen => root.controller.unfold(key, isOpen)
            }
        }
    }

    component ModeOption: MenuOption {
        required property int mode

        iconName: root.controller.multihop === mode ? "icon-checkmark" : ""
        hasIconSpace: true
        enabled: root.controller.canChange
        onTriggered: root.controller.setMultihop(mode)
    }

    Menu {
        id: pageMenu

        MenuOption {
            iconName: "icon-filter"
            text: Tr.now.text("", "Filters")
            onTriggered: root.controller.openFilter()
        }

        MenuTitle {
            text: Tr.now.text("select-location-view", "Multihop mode")
        }

        // The numbers are those of `settings::Multihop`.
        ModeOption {
            mode: 0
            text: Tr.now.text("select-location-view", "When needed")
        }

        ModeOption {
            mode: 1
            text: Tr.now.text("select-location-view", "Always")
        }

        ModeOption {
            mode: 2
            text: Tr.now.text("select-location-view", "Never")
        }

        MenuDivider {}

        MenuOption {
            iconName: "icon-history-remove"
            text: root.controller.hasRecents ? Tr.now.text("select-location-view", "Disable recents") : Tr.now.text("select-location-view", "Enable recents")
            onTriggered: root.controller.switchRecents()
        }
    }

    Menu {
        id: placeMenu

        MenuOption {
            visible: root.controller.canBeEntry
            iconName: "icon-location-add"
            text: Tr.now.text("", "Set as entry")
            onTriggered: root.controller.useAsEntry()
        }

        MenuOption {
            visible: root.controller.canBeExit
            iconName: "icon-location-add"
            text: Tr.now.text("", "Set as exit")
            onTriggered: root.controller.useAsExit()
        }

        MenuDivider {
            visible: root.controller.canBeEntry || root.controller.canBeExit
        }

        MenuTitle {
            text: root.controller.menuTitle
        }

        Repeater {
            model: root.controller.menuLists

            MenuOption {
                required property string key
                required property bool isUsable

                required text
                required name
                enabled: isUsable
                onTriggered: root.controller.addToList(key)
            }
        }

        MenuOption {
            iconName: "icon-add"
            text: Tr.now.text("", "New list")
            name: root.controller.newListName
            onTriggered: root.controller.newList(true)
        }
    }

    Menu {
        id: listMenu

        MenuOption {
            iconName: "icon-edit"
            text: Tr.now.text("custom-list-feature", "Edit name")
            onTriggered: root.controller.editName()
        }

        MenuOption {
            iconName: "icon-trash"
            text: Tr.now.text("custom-list-feature", "Delete")
            onTriggered: root.controller.askToDelete()
        }
    }

    Menu {
        id: placeInListMenu

        MenuOption {
            iconName: "icon-trash"
            text: Tr.now.text("", "Remove from list")
            onTriggered: root.controller.removeFromList()
        }
    }

    ListNameDialog {
        controller: root.controller
    }

    ConfirmDialog {
        shown: root.controller.asksAboutRecents
        title: ""
        name: text
        iconName: "icon-info-circle"
        text: Tr.now.text("locations-feature", "Disabling recents will also clear history.")
        cancelText: Tr.now.text("", "Cancel")
        confirmText: Tr.now.text("", "Disable")
        destructive: true
        onCancelRequested: root.controller.keepRecents()
        onConfirmed: root.controller.disableRecents()
    }

    ConfirmDialog {
        shown: root.controller.asksToDelete
        title: ""
        name: text
        iconName: "icon-alert-circle"
        iconColor: Theme.nosePink
        text: root.controller.deletionQuestion
        cancelText: Tr.now.text("", "Cancel")
        confirmText: Tr.now.text("", "Delete list")
        destructive: true
        onCancelRequested: root.controller.keepList()
        onConfirmed: root.controller.deleteList()
    }
}

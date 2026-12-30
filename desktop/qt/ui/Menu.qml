// SPDX-License-Identifier: GPL-3.0-or-later
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import QtQuick.Templates as T

// The menu behind a button, with `MenuOption`, `MenuTitle` and `MenuDivider` in it. The arrow keys, Home
// and End go through it, and so does Tab. What was chosen happens once it has closed.
MenuCard {
    id: root

    default property alias options: column.data
    property MenuOption chosen: null
    // Its right edge is that much to the left of the button's, unless it is to the right.
    property real inset: parent ? parent.width / 2 : 0
    property bool toTheRight: false

    // Under the button. With the keyboard its first entry gets the focus.
    function openFor(button: Item, byKeyboard: bool) {
        parent = button;
        focusReturn.remember(button);
        findPlace();
        open();
        if (byKeyboard)
            roving.focusStart();
        else
            column.forceActiveFocus();
    }

    gap: 4
    shadowBlur: 12
    shadowOpacity: 0.15
    x: parent && !toTheRight ? parent.width - inset - width : 0
    width: Math.min(implicitWidth, T.Overlay.overlay ? T.Overlay.overlay.width * 0.65 : implicitWidth)
    margins: 8
    horizontalPadding: 1
    verticalPadding: 9
    enter: PopupEntering { duration: Theme.menuMotion }
    exit: PopupLeaving { duration: Theme.menuMotion }
    modal: true
    dim: false
    focus: true
    closePolicy: T.Popup.CloseOnEscape | T.Popup.CloseOnPressOutside
    onAboutToShow: chosen = null
    onClosed: {
        const option = chosen;
        chosen = null;
        focusReturn.giveBack();
        if (option)
            option.triggered();
    }

    contentItem: Flickable {
        implicitWidth: column.implicitWidth
        implicitHeight: column.implicitHeight
        contentHeight: column.implicitHeight
        clip: contentHeight > height
        interactive: clip
        boundsBehavior: Flickable.StopAtBounds

        ColumnLayout {
            id: column

            width: parent.width
            spacing: 0
            Accessible.role: Accessible.PopupMenu
            Keys.onPressed: event => event.accepted = root.roving.press(event.key)
        }
    }

    readonly property FocusReturn focusReturn: FocusReturn {}
    readonly property FocusFollower follower: FocusFollower { view: root.contentItem }

    readonly property RovingFocus roving: RovingFocus {
        container: column
        wraps: true
        tabsThrough: true
    }

    readonly property Instantiator listeners: Instantiator {
        model: column.children
        delegate: Connections {
            required property var modelData
            target: modelData instanceof MenuOption ? modelData : null

            function onClicked() {
                root.chosen = target;
                root.close();
            }
        }
    }
}

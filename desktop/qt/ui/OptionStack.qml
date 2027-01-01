// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts

// A setting with its options under it: `OptionRow`, `SplitOptionRow`, `InputOptionRow` and `CheckOptionRow`.
// Tab stops at the option that is chosen, and the arrow keys go from there. They don't choose.
ColumnLayout {
    id: root

    required property string title
    property string footer: ""
    default property alias options: column.data
    property alias headerActions: header.actions
    // See `DarkPlaces`.
    readonly property real litFrom: header.height

    // For the setting that the user has been taken to.
    function takeFocus() {
        roving.focusStart();
    }

    function flash() {
        header.flash();
    }

    Layout.fillWidth: true
    spacing: 4

    ColumnLayout {
        id: column

        spacing: 1
        Accessible.role: Accessible.List
        Accessible.name: root.title
        Keys.onPressed: event => event.accepted = roving.press(event.key)

        StackHeader {
            id: header

            title: root.title
        }
    }

    Note {
        Layout.leftMargin: 16
        Layout.rightMargin: 16
        visible: text !== ""
        text: root.footer
    }

    RowPlaces {
        container: column
        outlined: true
    }

    RovingFocus {
        id: roving

        container: column
    }
}

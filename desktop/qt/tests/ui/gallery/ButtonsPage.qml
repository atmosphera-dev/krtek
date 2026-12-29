// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts
import Krtek.Ui

RowLayout {
    spacing: 24

    ColumnLayout {
        Layout.alignment: Qt.AlignTop
        Layout.preferredWidth: 360
        spacing: 12

        ActionButton { kind: ActionButton.Main; text: "Main" }
        ActionButton { kind: ActionButton.Secondary; text: "Secondary" }
        ActionButton { kind: ActionButton.Cancel; text: "Cancel" }
        ActionButton { kind: ActionButton.Destructive; text: "Destructive" }
        ActionButton { kind: ActionButton.OutlinedDanger; text: "Log out" }
        ActionButton { kind: ActionButton.Main; text: "Off"; enabled: false }
        ActionButton { kind: ActionButton.Main; text: "Busy"; busy: true }
        ActionButton { text: "Opens a page elsewhere"; iconName: "open-in-new" }
        ActionButton { text: "A button with a text that is so long that it takes two lines or even more" }
        ButtonPair {
            ActionButton { kind: ActionButton.Cancel; text: "Keep editing" }
            ActionButton { kind: ActionButton.Destructive; text: "Discard"; Component.onCompleted: forceActiveFocus(Qt.TabFocusReason) }
        }
    }

    ColumnLayout {
        Layout.alignment: Qt.AlignTop
        Layout.preferredWidth: 360
        spacing: 12

        RowLayout {
            spacing: 20
            IconButton { iconName: "settings"; text: "Settings"; iconSize: 28 }
            IconButton { iconName: "close"; text: "Close" }
            IconButton { iconName: "more-vert"; text: "More"; enabled: false }
            Spinner { size: 16 }
            Spinner {}
            Spinner { size: 48 }
            Dot {}
        }
        TextAction { iconName: "add"; text: "Add rule" }
        TextAction { text: "Edit local rules" }
        TextAction { iconName: "add"; text: "Add domain"; enabled: false }
        TextButton { text: "Add time" }
        RowLayout {
            Checkbox { text: "On"; on: true }
            Checkbox { text: "Off"; on: false }
            Checkbox { text: "Dimmed"; on: true; enabled: false }
        }
        RowLayout {
            Chip { text: "Owned"; removable: true }
            Chip { text: "Providers: 3"; removable: true }
            Chip { text: "Setting: DAITA" }
        }
        SavedChip { text: "1234 5678 9012 3456"; removeText: "Forget" }
        ProgressBar { progress: 0.42; description: "Progress" }
    }
}

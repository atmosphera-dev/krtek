// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts
import Krtek.Ui

PageFrame {
    id: root

    required property OverridesTextController controller

    title: Tr.now.text("settings-import", "Import via text")

    actions: IconButton {
        iconName: "icon-checkmark"
        text: Tr.now.text("", "Save")
        color: Theme.value
        hoverColor: Theme.ink
        onClicked: root.controller.save()
    }

    // It takes the whole page and scrolls by itself.
    ColumnLayout {
        Layout.minimumHeight: root.bodyHeight
        Layout.maximumHeight: root.bodyHeight

        TextArea {
            Layout.bottomMargin: 8
            label: root.title
            value: root.controller.text
            onEdited: value => root.controller.setText(value)
        }
    }
}

// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts

// Something to turn on or off in a form.
FormRow {
    id: root

    required property bool on

    signal changeRequested(on: bool)

    focused: button.activeFocus
    onPressed: button.press()

    Item {
        Layout.fillWidth: true
    }

    SwitchButton {
        id: button

        // The row has the outline.
        ringed: false
        text: root.title
        on: root.on
        onChangeRequested: on => root.changeRequested(on)
    }
}

// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts
import Krtek.Ui

Item {
    Dialog {
        shown: true
        title: "Troubleshoot"
        iconName: "info"
        Repeater { model: 12; DialogText { required property int index; text: (index + 1) + ". A step that takes more than one line, because it explains what to do and where to do it." } }
        buttons: [
            ActionButton { kind: ActionButton.Main; text: "Send problem report" },
            ActionButton { raised: true; text: "Back" }
        ]
    }
}

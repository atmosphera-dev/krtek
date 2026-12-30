// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts
import Krtek.Ui

// Read to screen readers when it changes. Without a text it takes no more than its `Layout.minimumHeight`.
Note {
    Layout.preferredHeight: text !== "" ? implicitHeight : 0
    Accessible.role: Accessible.StaticText
    Accessible.name: text
    onTextChanged: changed => {
        if (changed !== "")
            Accessible.announce(changed);
    }
}

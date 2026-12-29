// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts

// Options for the whole page, without a title of their own. The keys are those of an `OptionStack`.
ColumnLayout {
    id: root

    // For screen readers.
    required property string label

    Layout.fillWidth: true
    spacing: -1
    Accessible.role: Accessible.List
    Accessible.name: label
    Keys.onPressed: event => event.accepted = roving.press(event.key)

    RowPlaces {
        container: root
        outlined: true
    }

    RovingFocus {
        id: roving

        container: root
    }
}

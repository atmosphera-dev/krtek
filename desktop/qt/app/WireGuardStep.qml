// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts
import Krtek.Ui

// One step of the page about the tunnel: what is on it, and what the page has to know about it.
ColumnLayout {
    // Of the button beside Cancel. Without one the step has neither.
    property string saveText: ""
    // Where the user types first.
    property Item firstField: null

    function save() {}

    spacing: Theme.groupGap
}

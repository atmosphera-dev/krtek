// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick

// Reads a text to screen readers when it changes, without taking the focus.
Item {
    property string text: ""

    Accessible.ignored: true
    onTextChanged: {
        if (text !== "")
            Accessible.announce(text);
    }
}

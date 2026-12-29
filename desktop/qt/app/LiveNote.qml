// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import Krtek.Ui

// Read to screen readers when it changes.
Note {
    Accessible.role: Accessible.StaticText
    Accessible.name: text
    onTextChanged: {
        if (text !== "")
            Accessible.announce(text);
    }
}

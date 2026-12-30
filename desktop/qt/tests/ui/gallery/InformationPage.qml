// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import Krtek.Ui

Item {
    InfoDialog {
        shown: true
        subject: "lock"
        important: 1
        texts: ["The first sentence names the setting and explains what it does.",
                "The consequence stands out below the line.",
                "Further details can wrap without pushing the button out of the window."]
    }
}

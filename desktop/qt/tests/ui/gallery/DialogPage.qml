// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts
import Krtek.Ui

Item {
    Group { width: 400; ActionRow { title: "Behind the dialog"; iconName: "info" } ActionRow { title: "Dark"; iconName: "info"; opensPage: true } }

    ConfirmDialog {
        shown: true
        title: "Discard changes?"
        text: "What you have entered on this page is lost then. This is a text that takes two lines."
        cancelText: "Keep editing"
        confirmText: "Discard"
        destructive: true
    }
}

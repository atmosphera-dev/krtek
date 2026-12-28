// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import Krtek.Ui

Window {
    id: window

    width: Theme.windowWidth
    height: Theme.windowHeight
    minimumWidth: Theme.smallestWindowWidth
    minimumHeight: Theme.smallestWindowHeight
    title: "Krtek"
    color: Theme.background

    Binding {
        target: Theme
        property: "windowSize"
        value: Qt.size(window.width, window.height)
    }
}

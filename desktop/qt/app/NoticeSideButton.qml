// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import Krtek.Ui

// Next to the text of a notice: opens its link, explains it, or closes it.
IconButton {
    required property var notice

    visible: notice.sideAction !== Words.Nothing
    iconName: ["icon-info-circle", "icon-external", "icon-info-circle", "icon-cross-circle"][notice.sideAction]
    text: notice.sideActionText
    iconSize: 16
    reach: 8
    color: Theme.value
    hoverColor: Theme.ink
}

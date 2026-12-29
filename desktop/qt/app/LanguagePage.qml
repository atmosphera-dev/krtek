// SPDX-License-Identifier: GPL-3.0-or-later
pragma ComponentBehavior: Bound

import QtQuick
import Krtek.Ui

PageFrame {
    id: root

    required property InterfaceController controller

    title: Tr.now.text("select-language-nav", "Select language")
    middleItem: names.count > 0 ? names.itemAt(controller.language) : null

    OptionList {
        label: root.title

        Repeater {
            id: names

            model: root.controller.languages

            OptionRow {
                required property int index
                required property string modelData

                level: 0
                wraps: false
                leftPadding: 17
                text: modelData
                selected: index === root.controller.language
                onClicked: root.controller.chooseLanguage(index)
            }
        }
    }
}

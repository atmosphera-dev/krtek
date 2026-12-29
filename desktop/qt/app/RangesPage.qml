// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import Krtek.Ui

EditorPage {
    id: root

    required property RangesController controller

    editor: controller
    title: Tr.now.text("wireguard-tunnel-feature", "Edit routed ranges")
    saveText: Tr.now.text("wireguard-tunnel-feature", "Save ranges")

    RangeFields {
        enabled: !root.controller.isSaving
        ranges: root.controller.ranges
        defaultRoutes: root.controller.defaultRoutes
    }
}

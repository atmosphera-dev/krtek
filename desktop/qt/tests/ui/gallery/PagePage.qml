// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts
import Krtek.Ui

// The right column with an editor in it.
Item {
    PageFrame {
        anchors.right: parent.right
        width: Theme.compact ? 364 : 456
        height: parent.height
        title: "Split DNS and a title that is too long for this page"
        actions: IconButton { iconName: "info"; text: "Info" }

        Heading { text: "Domains" }
        OutlinedField { label: "Domain"; value: "home.arpa"; removeText: "Remove" }
        Group { title: "Connection"; ActionRow { title: "Row 1" } ActionRow { title: "Row 2" } ActionRow { title: "Row 3" } ActionRow { title: "Row 4" } ActionRow { title: "Row 5" } ActionRow { title: "Row 6" } }
        Note { text: "If the server can't be reached, Krtek won't ask another DNS server." }

        footer: EditorFooter { errorText: "The settings could not be saved."; cancelText: "Cancel"; saveText: "Save" }
    }
}

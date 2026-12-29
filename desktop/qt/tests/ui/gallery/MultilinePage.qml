// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts
import Krtek.Ui

RowLayout {
    spacing: 24

    MultilineField { Layout.alignment: Qt.AlignTop; label: "Configuration" }

    MultilineField {
        Layout.alignment: Qt.AlignTop
        label: "Configuration"
        value: "[Interface]\nAddress = 10.8.0.2/32\nDNS = 10.8.0.1\n\n[Peer]\nEndpoint = a.very.long.domain.name.that.does.not.fit.into.the.field.example.org:51820\nAllowedIPs = 10.8.0.0/24\n\n\nThe last line"
    }
}

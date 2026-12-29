// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts
import Krtek.Ui

RowLayout {
    spacing: 24

    ColumnLayout {
        Layout.alignment: Qt.AlignTop
        Layout.preferredWidth: 360
        spacing: 12

        OutlinedField { label: "DNS server IP"; placeholder: "192.168.1.1"; hint: "Enter the IP address of your router or DNS server." }
        OutlinedField { id: focused; label: "Domain"; value: "home.arpa"; removeText: "Remove"; }
        OutlinedField { label: "Range"; value: "300.0.0.1"; problemText: "This is not a range."; removeText: "Remove"; removable: false }
        OutlinedField { label: "A label that is far too long for the edge of this box, and is cut"; value: "a.very.long.domain.name.that.does.not.fit.into.the.field.example.org"; removeText: "Remove" }
        OutlinedField { label: "Dimmed"; value: "10.0.0.0/8"; enabled: false }
        RepeatedFields { rows: FieldRows {} label: "Range"; placeholder: "10.0.0.0/8"; addText: "Add range" }
    }

    ColumnLayout {
        Layout.alignment: Qt.AlignTop
        Layout.preferredWidth: 360
        spacing: 12

        FilledField { label: "Profile name" }
        FilledField { label: "Profile name"; value: "Home" }
        FilledField { label: "Private key"; value: "secret"; secret: true }
        FilledField { label: "Profile name"; value: "Home"; problemText: "This name is taken" }
        SearchField { label: "Search"; placeholderText: "Search for..."; clearText: "Clear" }
        SearchField { label: "Search"; value: "Got"; clearText: "Clear" }
        SearchField { label: "Search"; value: "Got"; clearText: "Clear"; isPale: true }
        RowLayout {
            SmallField { label: "Port"; value: "51820"; Layout.fillWidth: false; implicitWidth: 102 }
            SmallField { label: "Port"; value: "999999"; invalid: true; Layout.fillWidth: false; implicitWidth: 102 }
            SmallField { label: "Port"; placeholderText: "Port"; Layout.fillWidth: false; implicitWidth: 102 }
        }
        AccountField { label: "Account number"; value: "1234567890" }
        AccountField { label: "Account number"; invalid: true }
        StatusLine { text: "Checking account number"; busy: true }
        CodeField { label: "Voucher"; value: "ABCD12" }
    }

    Component.onCompleted: focused.focusInput()
}

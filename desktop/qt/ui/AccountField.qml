// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts

// The account number, in groups of four digits. It can be hidden from who else looks at the screen.
FocusScope {
    id: root

    required property string label
    property string value: ""
    property bool numberHidden: false
    // The number can be hidden also while it can't be changed.
    property bool canType: true
    property bool invalid: false
    property string hint: ""

    signal edited(value: string)
    signal hideRequested(hidden: bool)
    signal accepted

    function focusInput() {
        input.forceActiveFocus(Qt.TabFocusReason);
    }

    Layout.fillWidth: true
    implicitWidth: 240
    implicitHeight: column.implicitHeight

    ColumnLayout {
        id: column

        anchors.fill: parent
        spacing: 8

        LineText {
            Layout.fillWidth: true
            Layout.leftMargin: 4
            text: root.label
            color: Theme.value
            Accessible.ignored: true
        }

        Rectangle {
            Layout.fillWidth: true
            implicitHeight: 64
            radius: 4
            color: Theme.panel
            border.color: root.invalid ? Theme.nosePink : input.activeFocus ? Theme.hatYellow : Theme.controlOutline

            RowLayout {
                anchors.fill: parent
                anchors.topMargin: 1
                anchors.bottomMargin: 1
                anchors.leftMargin: 17
                anchors.rightMargin: 17
                spacing: 12

                GroupedInput {
                    id: input

                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    focus: true
                    enabled: root.canType
                    opacity: enabled ? 1 : 0.6
                    look: length > 0 ? Theme.accountNumber : Theme.accountPlaceholder
                    label: root.label
                    hint: root.hint
                    value: root.value
                    secret: root.numberHidden
                    placeholderText: "0000 0000 0000 0000"
                    onEdited: value => root.edited(value)
                    onAccepted: root.accepted()
                }

                IconButton {
                    iconName: root.numberHidden ? "visibility-off" : "visibility"
                    text: root.numberHidden ? Tr.now.text("accessibility", "Show account number")
                        : Tr.now.text("accessibility", "Hide account number")
                    onClicked: root.hideRequested(!root.numberHidden)
                }
            }
        }
    }
}

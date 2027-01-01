// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts

// A field for addresses, ranges and domains. Its label is on the edge of the box.
FocusScope {
    id: root

    required property string label
    property string value: ""
    property string placeholder: ""
    // Takes the place of `hint` while the value is wrong.
    property string problemText: ""
    property string hint: ""
    // For a field that can be removed. The button stays in place when there is nothing to remove.
    property string removeText: ""
    property bool removable: true
    property alias splitsLines: input.splitsLines
    property alias maximumLength: input.maximumLength

    readonly property bool invalid: problemText !== ""

    signal edited(value: string)
    signal linesPasted(text: string, start: int, end: int)
    signal removeRequested
    signal accepted

    function focusInput() {
        input.forceActiveFocus(Qt.TabFocusReason);
    }

    Layout.fillWidth: true
    implicitWidth: column.implicitWidth
    implicitHeight: column.implicitHeight

    ColumnLayout {
        id: column

        anchors.fill: parent
        spacing: 8

        RowLayout {
            // The upper half of the label.
            Layout.topMargin: 8
            spacing: 12

            Rectangle {
                Layout.fillWidth: true
                implicitWidth: 100
                implicitHeight: 56
                radius: Theme.radius
                color: Theme.panel
                opacity: root.enabled ? 1 : Theme.dimmed
                border.color: root.invalid ? Theme.nosePink : input.activeFocus ? Theme.hatYellow : Theme.edge

                FieldInput {
                    id: input

                    anchors.fill: parent
                    focus: true
                    leftPadding: 17
                    rightPadding: 17
                    // The letters are one pixel below the middle, as in the old app.
                    spaceAbove: 2
                    label: root.label
                    value: root.value
                    placeholderText: root.placeholder
                    problemText: root.problemText
                    hint: root.hint
                    onEdited: value => root.edited(value)
                    onLinesPasted: (text, start, end) => root.linesPasted(text, start, end)
                    onAccepted: root.accepted()
                }

                Rectangle {
                    anchors.left: parent.left
                    anchors.leftMargin: 13
                    anchors.verticalCenter: parent.top
                    width: Math.min(name.implicitWidth + 8, parent.width - 26)
                    height: name.implicitHeight
                    radius: 4
                    color: Theme.background

                    LineText {
                        id: name

                        anchors.fill: parent
                        anchors.leftMargin: 4
                        anchors.rightMargin: 4
                        look: Theme.small
                        text: root.label
                        color: Theme.value
                        Accessible.ignored: true
                    }
                }
            }

            IconButton {
                visible: root.removeText !== ""
                enabled: root.removable
                iconName: "close"
                text: root.removeText
                onClicked: root.removeRequested()
            }
        }

        Note {
            visible: text !== ""
            text: root.invalid ? root.problemText : root.hint
            color: root.invalid ? Theme.nosePink : Theme.value
            Accessible.ignored: true
        }
    }
}

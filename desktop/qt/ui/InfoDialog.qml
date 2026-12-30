// SPDX-License-Identifier: GPL-3.0-or-later
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts

Dialog {
    id: root

    required property string subject
    property string heading: ""
    required property list<string> texts
    property bool marked: false
    property bool warning: false
    property int splitAt: -1
    property int important: -1
    property int caution: -1
    property int emphasizeTail: -1
    property string closeText: Tr.now.text("", "Got it!")
    readonly property list<string> paragraphs: Tr.now.separateLead(texts, splitAt)
    readonly property bool single: paragraphs.length === 1

    title: ""
    name: heading !== "" ? heading : marked ? plain.text : texts.join(" ")
    topPadding: 25
    buttonMargin: 0
    preferredBodyHeight: measure.implicitHeight

    buttons: ActionButton {
        slim: true
        raised: true
        text: root.closeText
        onClicked: root.cancelRequested()
    }

    Item {
        Layout.fillWidth: true
        Layout.fillHeight: true
        implicitHeight: copy.implicitHeight

        PlainText {
            id: plain
            marked: root.marked ? root.texts.join(" ") : ""
        }

        // Reserve the footprint of the full-width paragraphs and large dialog icon.
        // A longer translation or narrower lead can still grow the content and scroll.
        ColumnLayout {
            id: measure

            visible: false
            width: parent.width
            spacing: 12

            Item {
                implicitHeight: 64
            }

            UiText {
                Layout.fillWidth: true
                visible: root.heading !== ""
                look: Theme.pageTitle
                text: root.heading
                wrapMode: Text.Wrap
                Accessible.ignored: true
            }

            Repeater {
                model: root.texts

                DialogText {
                    required property string modelData
                    textFormat: root.marked ? Text.StyledText : Text.PlainText
                    text: modelData
                    Accessible.ignored: true
                }
            }
        }

        ColumnLayout {
            id: copy

            anchors.verticalCenter: parent.verticalCenter
            width: parent.width
            spacing: 12

            UiText {
                Layout.fillWidth: true
                visible: root.heading !== ""
                look: Theme.pageTitle
                text: root.heading
                wrapMode: Text.Wrap
                Accessible.role: Accessible.Heading
            }

            IconLine {
                glyph: root.subject
                stacked: root.single
                color: root.warning ? Theme.nosePink : Theme.hatYellow
                iconSize: root.single ? 40 : 24
                columnSpacing: 12

                MarkedText {
                    Layout.fillWidth: true
                    horizontalAlignment: root.single ? Text.AlignHCenter : Text.AlignLeft
                    look: Theme.strongDialogText
                    color: root.warning ? Theme.nosePink : Theme.ink
                    textFormat: root.marked ? Text.StyledText : Text.PlainText
                    text: root.paragraphs[0] ?? ""
                }
            }

            Rectangle {
                Layout.fillWidth: true
                implicitHeight: 1
                visible: !root.single
                color: Theme.menuEdge
            }

            ColumnLayout {
                Layout.fillWidth: true
                visible: !root.single
                spacing: 10

                Repeater {
                    model: Math.max(0, root.paragraphs.length - 1)

                    MarkedText {
                        required property int index
                        readonly property int line: index + 1
                        readonly property string paragraph: root.paragraphs[line] ?? ""
                        readonly property bool strong: line === root.important || line === root.caution

                        Layout.fillWidth: true
                        look: strong ? Theme.strongDialogText : Theme.dialogText
                        color: line === root.caution ? Theme.nosePink : strong ? Theme.ink : Theme.value
                        textFormat: root.marked || line === root.emphasizeTail ? Text.StyledText : Text.PlainText
                        text: line === root.emphasizeTail ? Tr.now.emphasizeAfterLead(paragraph) : paragraph
                    }
                }
            }
        }
    }
}

// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts
import Krtek.Ui

RowLayout {
    id: page

    spacing: 24

    ColumnLayout {
        Layout.alignment: Qt.AlignTop

        Repeater {
            model: [Theme.wordmark, Theme.status, Theme.longStatus, Theme.pageTitle, Theme.heading, Theme.title,
                Theme.body, Theme.text, Theme.strongText, Theme.dialogText, Theme.small, Theme.strongSmall,
                Theme.noticeTitle, Theme.noticeText, Theme.accountNumber]

            Rectangle {
                required property TextStyle modelData
                implicitWidth: sample.implicitWidth
                implicitHeight: sample.implicitHeight
                color: Theme.edge

                UiText {
                    id: sample
                    look: parent.modelData
                    text: "Krtek Hxgp 0123 4567 " + look.size + "/" + look.lineHeight
                }
            }
        }

        Repeater {
            model: ["\u0e40\u0e0a\u0e37\u0e48\u0e2d\u0e21\u0e15\u0e48\u0e2d", "\u1001\u103b\u102d\u1010\u103a\u1006\u1000\u103a", "\u041f\u043e\u0434\u043a\u043b\u044e\u0447\u0435\u043d\u043e", "\u63a5\u7d9a\u6e08\u307f"]

            UiText {
                required property string modelData
                look: Theme.title
                text: modelData
            }
        }
    }

    ColumnLayout {
        Layout.alignment: Qt.AlignTop

        Grid {
            columns: 8
            spacing: 8

            Repeater {
                model: ["account-circle", "vpn-key", "security", "place", "refresh", "auto-awesome", "info", "alt-route",
                    "add", "close", "check", "keyboard-arrow-right", "open-in-new", "settings", "visibility", "wifi"]

                Icon {
                    required property string modelData
                    glyph: modelData
                    color: Theme.hatYellow
                }
            }
        }

        UiText {
            Layout.preferredWidth: 300
            text: "A text of several lines, so that the distance between them can be seen. A text of several lines."
            wrapMode: Text.Wrap
            color: Theme.value
        }

        MarkedText {
            Layout.preferredWidth: 300
            color: Theme.value
            text: "<b>Some words</b>, but not all, are bold in a text of several lines."
        }

        LineText {
            Layout.preferredWidth: 200
            text: "One line that is too long for its place"
        }

        Mascot {
            Layout.preferredWidth: 296
            Layout.preferredHeight: 216
            reducedMotion: Theme.reducedMotion
            established: Mole.Disconnected
            destination: Mole.Both
        }
    }
}

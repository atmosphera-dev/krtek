// SPDX-License-Identifier: GPL-3.0-or-later
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts

// Slides beside each other, one of them in view. Left and Right go through them.
FocusScope {
    id: root

    required property list<Component> slides
    // For screen readers.
    required property string label
    property int current: 0
    property int minimumSlideHeight: 0
    property alias spacing: column.spacing

    readonly property bool atStart: current === 0
    readonly property bool atEnd: current === slides.length - 1

    function goTo(index: int) {
        current = Math.min(Math.max(index, 0), slides.length - 1);
    }

    Layout.fillWidth: true
    implicitWidth: 300
    implicitHeight: column.implicitHeight
    Accessible.role: Accessible.Grouping
    Accessible.name: label
    Keys.onLeftPressed: goTo(current - 1)
    Keys.onRightPressed: goTo(current + 1)

    ColumnLayout {
        id: column

        width: parent.width
        spacing: 16

        Item {
            Layout.fillWidth: true
            implicitHeight: Math.max(root.minimumSlideHeight, strip.height)
            clip: true

            Row {
                id: strip

                x: -root.current * root.width

                Behavior on x { NumberAnimation { duration: Theme.dialogMotion * 1.2; easing.type: Easing.InOutQuad } }

                Repeater {
                    model: root.slides

                    Loader {
                        id: slide

                        required property int index
                        required property Component modelData
                        readonly property bool shown: index === root.current

                        width: root.width
                        sourceComponent: modelData
                        opacity: shown ? 1 : 0.25
                        enabled: shown
                        Accessible.role: Accessible.Grouping
                        Accessible.ignored: !shown

                        Behavior on opacity { NumberAnimation { duration: Theme.dialogMotion; easing.type: Easing.InOutQuad } }
                    }
                }
            }
        }

        // The dots are in the middle, also with the buttons on one side of them.
        Item {
            Layout.fillWidth: true
            implicitHeight: 24

            RowLayout {
                anchors.centerIn: parent
                spacing: 8

                Repeater {
                    model: root.slides.length

                    BaseButton {
                        id: dot

                        required property int index
                        readonly property bool shown: index === root.current

                        implicitWidth: shown ? 24 : 8
                        implicitHeight: 8
                        enabled: !shown
                        text: Tr.now.text("accessibility", "Go to slide %(index)s", { index: index + 1 })
                        onClicked: root.goTo(index)

                        Behavior on implicitWidth { NumberAnimation { duration: Theme.quick } }

                        background: Rectangle {
                            radius: 4
                            color: dot.shown ? Theme.ink
                                : dot.down ? Qt.alpha(Theme.ink, 0.4)
                                : dot.hovered ? Theme.value
                                : Qt.alpha(Theme.ink, 0.2)

                            FocusRing {
                                visible: dot.visualFocus
                                innerRadius: 4
                            }
                        }
                    }
                }
            }

            RowLayout {
                anchors.right: parent.right
                anchors.verticalCenter: parent.verticalCenter
                spacing: 8

                IconButton {
                    iconName: "icon-chevron-left"
                    text: Tr.now.text("accessibility", "Previous slide")
                    hoverColor: Theme.value
                    reach: 4
                    enabled: !root.atStart
                    onClicked: root.goTo(root.current - 1)
                }

                IconButton {
                    iconName: "icon-chevron-right"
                    text: Tr.now.text("accessibility", "Next slide")
                    hoverColor: Theme.value
                    reach: 4
                    enabled: !root.atEnd
                    onClicked: root.goTo(root.current + 1)
                }
            }
        }
    }
}

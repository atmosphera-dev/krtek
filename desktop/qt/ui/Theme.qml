// SPDX-License-Identifier: GPL-3.0-or-later
pragma Singleton

import QtQuick

// Colors, type and sizes, those of the Electron app (krtek-tokens.ts, layout.ts) and of Android.
QtObject {
    id: root

    // The window tells its size, and C++ what the desktop says about motion.
    property size windowSize: Qt.size(windowWidth, windowHeight)
    property bool reducedMotion: false

    readonly property int windowWidth: 800
    readonly property int windowHeight: 640
    readonly property int smallestWindowWidth: 640
    readonly property int smallestWindowHeight: 480

    // In a small window the paddings and the slots of the left column are smaller.
    readonly property bool compact: windowSize.width < 720 || windowSize.height < 560

    // Colors
    readonly property color background: "#000000"
    readonly property color panel: "#14120f"
    readonly property color edge: "#221f1b"
    readonly property color menuPanel: "#1c1915"
    readonly property color menuEdge: "#3a342c"
    readonly property color hatYellow: "#f3c12e"
    readonly property color hatYellowDark: "#d6aa29"
    readonly property color nosePink: "#f2a79a"
    readonly property color nosePinkDark: "#d69489"
    readonly property color noticeEdge: Qt.alpha(nosePink, 0.3)
    readonly property color noticeTrack: Qt.alpha(nosePink, 0.12)
    readonly property color grassGreen: "#6ec244"
    // The status of a connection: positive, neutral, muted, paused, negative.
    readonly property list<color> toneColors: [hatYellow, ink, value, grassGreen, nosePink]
    readonly property color ink: "#f5efe6"
    readonly property color value: "#a59b8f"
    readonly property color chevron: "#6e655b"
    // For a text that is only there while nothing else is.
    readonly property color faint: Qt.alpha(ink, 0.4)
    readonly property color sectionLine: Qt.alpha(ink, 0.2)
    readonly property color controlOutline: "#544c40"
    readonly property color scrim: Qt.rgba(0, 0, 0, 0.67)
    // What is in a row: options under it, and what is under the mouse or pressed there.
    readonly property color chipHover: "#1f1c18"
    readonly property color optionHover: "#2e2a24"
    readonly property color optionPressed: "#3a342c"
    readonly property color progressTrack: "#0e0c0a"

    readonly property real dimmed: 0.36

    // Type
    readonly property TextStyle status: TextStyle { display: true; weight: Font.DemiBold; size: 36; lineHeight: 44 }
    readonly property TextStyle longStatus: TextStyle { display: true; weight: Font.DemiBold; size: root.compact ? 22 : 26; lineHeight: 44 }
    readonly property TextStyle wordmark: TextStyle { display: true; weight: Font.DemiBold; size: 26; lineHeight: 32 }
    readonly property TextStyle bigTitle: TextStyle { display: true; weight: Font.DemiBold; size: 26; lineHeight: 32 }
    readonly property TextStyle pageTitle: TextStyle { display: true; weight: Font.DemiBold; size: 23; lineHeight: 30 }
    readonly property TextStyle heading: TextStyle { display: true; weight: Font.DemiBold; size: 17; lineHeight: 24 }
    readonly property TextStyle title: TextStyle { weight: Font.DemiBold; size: 16; lineHeight: 22 }
    readonly property TextStyle boldTitle: TextStyle { weight: Font.Bold; size: 16; lineHeight: 22 }
    readonly property TextStyle body: TextStyle { size: 16; lineHeight: 22 }
    readonly property TextStyle boldBody: TextStyle { weight: Font.Bold; size: 16; lineHeight: 22 }
    // All digits have the same width.
    readonly property TextStyle digits: TextStyle { size: 16; lineHeight: 22; equalDigits: true }
    readonly property TextStyle hiddenDigits: TextStyle { size: 16; lineHeight: 22; letterSpacing: 1 }
    readonly property TextStyle newNumber: TextStyle { weight: Font.Bold; size: 20; lineHeight: 26 }
    // What came of something, in capitals.
    readonly property TextStyle outcome: TextStyle { weight: Font.Bold; size: 16; lineHeight: 20 }
    readonly property TextStyle text: TextStyle { size: 14; lineHeight: 20 }
    readonly property TextStyle strongText: TextStyle { weight: Font.DemiBold; size: 14; lineHeight: 20 }
    readonly property TextStyle savedAccount: TextStyle { weight: Font.DemiBold; size: 14; lineHeight: 20; equalDigits: true }
    readonly property TextStyle dialogText: TextStyle { size: 15; lineHeight: 21 }
    readonly property TextStyle strongDialogText: TextStyle { weight: Font.DemiBold; size: 15; lineHeight: 21 }
    readonly property TextStyle small: TextStyle { size: 12; lineHeight: 16 }
    readonly property TextStyle strongSmall: TextStyle { weight: Font.DemiBold; size: 12; lineHeight: 16 }
    readonly property TextStyle noticeTitle: TextStyle { weight: Font.DemiBold; size: root.compact ? 13 : 14; lineHeight: 20 }
    readonly property TextStyle noticeText: TextStyle { size: root.compact ? 12 : 13; lineHeight: root.compact ? 17 : 18 }
    readonly property TextStyle account: TextStyle { size: root.compact ? 13 : 14; lineHeight: 20 }
    readonly property TextStyle accountNumber: TextStyle { weight: Font.DemiBold; size: 20; lineHeight: 26; equalDigits: true }
    readonly property TextStyle accountPlaceholder: TextStyle { size: 20; lineHeight: 26; equalDigits: true }

    // Shapes
    readonly property int radius: 16
    readonly property int rowHeight: 56
    readonly property int focusWidth: 2

    // The two columns. Both grow together, then only the right one, then the space around them.
    readonly property int leftColumnLeast: 276
    readonly property int leftColumnMost: 344
    readonly property int rightColumnLeast: 364
    readonly property int rightColumnMost: 480
    readonly property real leftColumnWidth: Math.min(leftColumnMost, leftColumnLeast + (windowSize.width - smallestWindowWidth) / 2)

    readonly property int sidePadding: compact ? 14 : 24
    readonly property int titleBarHeight: compact ? 52 : 64
    readonly property int bottomBarHeight: compact ? 52 : 68
    readonly property int mascotHeight: 216
    readonly property int noticeHeight: compact ? 164 : 172
    readonly property int notePadding: compact ? 2 : 6
    readonly property int gearGap: compact ? 8 : 14
    readonly property int accountGap: compact ? 6 : 7
    readonly property bool noticeIcon: !compact
    readonly property int pageLeft: compact ? 4 : 8
    readonly property int pageRight: compact ? 16 : 24
    readonly property int mainTop: compact ? 8 : 16

    readonly property int groupGap: 16
    readonly property int sectionGap: 8

    // Motion, in milliseconds
    // The curves of a browser. Easing.bezierCurve takes a QVariantList on Qt 6.8.
    readonly property list<var> ease: [0.25, 0.1, 0.25, 1, 1, 1]
    readonly property list<var> easeInOut: [0.42, 0, 0.58, 1, 1, 1]
    readonly property int quick: reducedMotion ? 0 : 150
    readonly property int dialogMotion: reducedMotion ? 0 : 250
    readonly property int menuMotion: reducedMotion ? 0 : 100
    readonly property int pageMotion: reducedMotion ? 0 : 450
}

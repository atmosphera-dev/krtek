// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtTest
import Krtek.Ui

TestCase {
    name: "Theme"

    function test_backgroundIsBlackAndOpaque() {
        verify(Qt.colorEqual(Theme.background, "black"));
    }

    function test_smallestWindowIsNotLargerThanTheFirst() {
        verify(Theme.smallestWindowWidth <= Theme.windowWidth);
        verify(Theme.smallestWindowHeight <= Theme.windowHeight);
    }
}

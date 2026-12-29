// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtTest

// What the tests of the controls have in common. `spy(item, "signal")` counts and records a signal.
TestCase {
    id: test

    width: 400
    height: 600
    visible: true
    when: windowShown

    Component {
        id: spies

        SignalSpy {}
    }

    function make(component, properties) {
        const item = createTemporaryObject(component, test, properties ?? {});
        verify(item);
        waitForRendering(item);
        return item;
    }

    // A picture is one of the window, with everything that is at this place. So the others are hidden for it.
    function pictureOf(item, ...others) {
        for (const other of others)
            other.visible = false;
        const picture = grabImage(item);
        for (const other of others)
            other.visible = true;
        return picture;
    }

    function spy(item, signal) {
        return createTemporaryObject(spies, test, { target: item, signalName: signal });
    }

    // All items inside of a type, in the order of the file.
    function parts(item, type) {
        const found = [];
        for (const child of item.children) {
            if (child.toString().match("^([a-z]+::)*" + type + "(_QML|\\()"))
                found.push(child);
            found.push(...parts(child, type));
        }
        return found;
    }

    function shownParts(item, type) {
        return parts(item, type).filter(part => part.visible);
    }

    function middle(item) {
        return item.mapToItem(test, item.width / 2, item.height / 2);
    }

    // The centers are on one line, up to half a pixel.
    function verifySameLine(items) {
        for (const item of items)
            fuzzyCompare(middle(item).y, middle(items[0]).y, 0.51, item + " is not on the line of " + items[0]);
    }

    function verifyInside(item, outer) {
        const corner = item.mapToItem(outer, 0, 0);
        verify(corner.x >= 0 && corner.x + item.width <= outer.width + 0.01, item + " is too wide");
        verify(corner.y >= 0 && corner.y + item.height <= outer.height + 0.01, item + " is too high");
    }

    function ringOf(control) {
        return parts(control, "FocusRing")[0];
    }
}

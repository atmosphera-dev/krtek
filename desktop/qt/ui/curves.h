// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QEasingCurve>
#include <QObject>
#include <QQmlEngine>

namespace krtek::ui {

// How a browser moves things. Each one is whole, for `easing`: the list of points for `easing.bezierCurve` has
// another type in Qt 6.8 than in later versions.
class Curves : public QObject {
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(QEasingCurve ease READ ease CONSTANT FINAL)
    Q_PROPERTY(QEasingCurve easeInOut READ easeInOut CONSTANT FINAL)

public:
    using QObject::QObject;

    QEasingCurve ease() const;
    QEasingCurve easeInOut() const;
};

} // namespace krtek::ui

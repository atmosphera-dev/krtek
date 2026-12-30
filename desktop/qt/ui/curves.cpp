// SPDX-License-Identifier: GPL-3.0-or-later
#include "curves.h"

#include <QPointF>

namespace krtek::ui {

namespace {

// From 0 to 1, pulled by these two points, as `cubic-bezier` in CSS.
QEasingCurve pulledBy(QPointF first, QPointF second) {
    QEasingCurve curve(QEasingCurve::BezierSpline);
    curve.addCubicBezierSegment(first, second, {1, 1});
    return curve;
}

} // namespace

QEasingCurve Curves::ease() const {
    return pulledBy({0.25, 0.1}, {0.25, 1});
}

QEasingCurve Curves::easeInOut() const {
    return pulledBy({0.42, 0}, {0.58, 1});
}

} // namespace krtek::ui

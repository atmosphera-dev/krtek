// SPDX-License-Identifier: GPL-3.0-or-later
#include "dark-places.h"

#include "list-keys.h"

namespace krtek::ui {

namespace {

void addLitSpans(QQuickItem &item, QQuickItem &content, QList<Span> &spans) {
    // A page that is just being made has not placed its rows yet.
    item.ensurePolished();
    const auto children = item.childItems();
    for (auto *child : children) {
        if (!child->isVisible())
            continue;
        if (const auto litFrom = child->property("litFrom"); litFrom.isValid()) {
            child->ensurePolished();
            spans.append({child->mapToItem(&content, QPointF(0, litFrom.toReal())).y(),
                          child->mapToItem(&content, QPointF(0, child->height())).y()});
        } else
            addLitSpans(*child, content, spans);
    }
}

} // namespace

QList<QRectF> DarkPlaces::beside(QQuickItem *content, QQuickItem *shown) const {
    if (!content || !shown)
        return {};
    QList<Span> lit;
    addLitSpans(*content, *content, lit);
    const qreal top = shown->mapToItem(content, QPointF()).y();
    lit.append({top, top + shown->height()});
    QList<QRectF> places;
    for (const auto &[from, to] : spansBeside(lit, content->height()))
        places.append(QRectF(0, from, content->width(), to - from));
    return places;
}

} // namespace krtek::ui

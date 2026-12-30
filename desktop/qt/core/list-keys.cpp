// SPDX-License-Identifier: GPL-3.0-or-later
#include "list-keys.h"

#include <QtMinMax>

#include <algorithm>

namespace krtek {

std::optional<int> rowAfterKey(Qt::Key key, int current, int count, ListEnds ends) {
    const int last = highlightedOption(count - 1, count);
    const bool wraps = ends == ListEnds::Wrap;
    switch (key) {
    case Qt::Key_Down:
        return wraps && current >= last ? 0 : highlightedOption(current + 1, count);
    case Qt::Key_Up:
        return wraps && current <= 0 ? last : highlightedOption(current - 1, count);
    case Qt::Key_Home:
        return 0;
    case Qt::Key_End:
        return last;
    default:
        return {};
    }
}

std::optional<DropdownStep> dropdownStep(Qt::Key key, bool isOpen, int highlighted, int count) {
    const bool chooses = key == Qt::Key_Return || key == Qt::Key_Enter || key == Qt::Key_Space;
    if (!isOpen) {
        if (chooses || key == Qt::Key_Down || key == Qt::Key_Up)
            return DropdownStep{DropdownAction::Open};
        return {};
    }
    if (chooses)
        return DropdownStep{DropdownAction::Select, highlighted};
    if (key == Qt::Key_Escape)
        return DropdownStep{DropdownAction::Close};
    if (const auto index = rowAfterKey(key, highlighted, count, ListEnds::Stop))
        return DropdownStep{DropdownAction::Highlight, *index};
    return {};
}

int searchedOption(const QStringList &options, int current, const QString &typed) {
    const int count = static_cast<int>(options.size());
    for (int i = 1; i <= count; ++i) {
        const int index = (qMax(current, -1) + i) % count;
        if (index != current && options[index].startsWith(typed, Qt::CaseInsensitive))
            return index;
    }
    return current;
}

int highlightedOption(int highlighted, int count) {
    return qMax(qMin(highlighted, count - 1), 0);
}

MenuPlacement menuPlacement(qreal menuHeight, qreal spaceBelow, qreal spaceAbove) {
    return menuHeight > spaceBelow && menuHeight <= spaceAbove ? MenuPlacement::Above
                                                               : MenuPlacement::Below;
}

qreal scrolledToShow(qreal scrolled, qreal viewHeight, qreal top, qreal height) {
    return qMin(qMax(scrolled, top + height - viewHeight), top);
}

QList<Span> spansBeside(QList<Span> parts, qreal height) {
    std::ranges::sort(parts, {}, &Span::top);
    QList<Span> rest;
    qreal reached = 0;
    for (const auto &part : std::as_const(parts)) {
        if (part.top > reached)
            rest.append({reached, qMin(part.top, height)});
        reached = qMax(reached, part.bottom);
    }
    if (reached < height)
        rest.append({reached, height});
    return rest;
}

} // namespace krtek

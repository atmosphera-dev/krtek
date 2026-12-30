// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QStringList>
#include <Qt>

#include <optional>

namespace krtek {

// Where the arrow keys, Home and End lead in a list of `count` rows. Nothing for any other key.
// `current` can be -1 or behind the end, when the rows have changed.
enum class ListEnds { Stop, Wrap };
std::optional<int> rowAfterKey(Qt::Key key, int current, int count, ListEnds ends);

enum class DropdownAction { Open, Close, Highlight, Select };

struct DropdownStep {
    DropdownAction action;
    int index = 0; // The row to highlight or to select.

    bool operator==(const DropdownStep &) const = default;
};

// What a key does in a dropdown. Nothing for a key that isn't about it.
std::optional<DropdownStep> dropdownStep(Qt::Key key, bool isOpen, int highlighted, int count);

// The next option that starts with what was typed, in a list where typing chooses. It stays at `current` if
// there is no other one.
int searchedOption(const QStringList &options, int current, const QString &typed);

// The options can become fewer while the menu is open, or all go away. Then this is 0.
int highlightedOption(int highlighted, int count);

enum class MenuPlacement { Below, Above };

// Below, unless the menu only fits above.
MenuPlacement menuPlacement(qreal menuHeight, qreal spaceBelow, qreal spaceAbove);

// The nearest position to `scrolled` that shows all of what lies between `top` and `top + height`. If it
// is too high for that, it shows its beginning.
qreal scrolledToShow(qreal scrolled, qreal viewHeight, qreal top, qreal height);

struct Span {
    qreal top;
    qreal bottom;

    bool operator==(const Span &) const = default;
};

// What is left of a page of this height beside these parts of it, from top to bottom.
QList<Span> spansBeside(QList<Span> parts, qreal height);

} // namespace krtek

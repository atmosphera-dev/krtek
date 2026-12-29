// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QString>
#include <QVariantList>
#include <QVariantMap>

#include <initializer_list>
#include <utility>

namespace krtek {

// What goes into the places of a text: by name for %(name)s, in order for %s and %d.
struct TextArguments {
    TextArguments() = default;
    TextArguments(std::initializer_list<std::pair<QString, QVariant>> arguments)
        : named(arguments) {}
    explicit TextArguments(const QVariantMap &arguments) : named(arguments) {}
    explicit TextArguments(const QVariantList &arguments) : inOrder(arguments) {}

    bool isEmpty() const { return named.isEmpty() && inOrder.isEmpty(); }

    QVariantMap named;
    QVariantList inOrder;
};

// The color of <em>, which is also Theme.ink.
inline constexpr auto emphasisColor = "#f5efe6";

// Fills in the arguments. Without any the text stays as it is, also its "%%". A place without an
// argument stays visible.
QString formatText(const QString &text, const TextArguments &arguments);

// The same for a text with <b>, <em> or <a>, as `Text.StyledText`. Everything else, and all that comes
// with the arguments, is shown and never read as markup. The link of <a> is called "a".
QString formatStyledText(const QString &text, const TextArguments &arguments);

// A text from `formatStyledText` whose bold parts also have the color of <em>.
QString emphasizeBold(QString styled);

} // namespace krtek

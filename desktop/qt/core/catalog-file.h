// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "catalog-plural.h"

#include <QHash>
#include <QStringList>

#include <optional>

namespace krtek {

// The translations of one gettext file (.po).
class CatalogFile {
public:
    // Nothing, and the reason in `error`, for a file that is not complete.
    static std::optional<CatalogFile> parse(const QByteArray &contents, QString *error);

    // The forms of a text. Empty when it isn't in the file, or not translated.
    QStringList translations(const QString &context, const QString &id) const;
    const PluralRule &pluralRule() const { return m_pluralRule; }
    qsizetype size() const { return m_texts.size(); }

private:
    // With the context in front of the id, as gettext does it.
    QHash<QString, QStringList> m_texts;
    PluralRule m_pluralRule;
};

} // namespace krtek

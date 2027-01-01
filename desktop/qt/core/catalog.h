// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "catalog-file.h"
#include "catalog-format.h"
#include "catalog-language.h"
#include "catalog-message.h"

#include <QLocale>
#include <QObject>

namespace krtek {

// All texts of the app, in the language that the user has chosen. A text without a translation is
// shown in English.
class Catalog : public QObject {
    Q_OBJECT

public:
    explicit Catalog(QObject *parent = nullptr);

    // A code of `languages()`, or `systemLanguage`.
    void setLanguage(const QString &preferred);
    // The language of the texts, for example "pl" or "zh-CN".
    QString language() const { return m_language.code; }
    // For dates and numbers.
    QLocale locale() const { return QLocale(m_language.locale); }

    QString text(const Message &message, const TextArguments &arguments = {}) const;
    // Without arguments the number itself is the only one.
    QString plural(const PluralMessage &message, qint64 number,
                   const TextArguments &arguments = {}) const;
    // With <b>, <em> and <a>, see `formatStyledText`.
    QString styled(const Message &message, const TextArguments &arguments = {}) const;
    // A country or city, which the service names in English.
    QString location(const QString &englishName) const;

    // For texts that come from QML. C++ uses the functions above.
    QString translation(const QString &context, const QString &id) const;
    QString pluralTranslation(const QString &context, const QString &one, const QString &many,
                              qint64 number) const;

signals:
    void languageChanged();

private:
    // The file that has a translation: the app's own one before the shared one. Null when none has.
    const CatalogFile *fileWith(const QString &context, const QString &id) const;

    ChosenLanguage m_language;
    CatalogFile m_ownMessages;
    CatalogFile m_messages;
    CatalogFile m_locations;
};

} // namespace krtek

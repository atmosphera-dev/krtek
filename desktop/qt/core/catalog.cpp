// SPDX-License-Identifier: GPL-3.0-or-later
#include "catalog.h"

#include <QDir>
#include <QFile>
#include <QLoggingCategory>

using namespace Qt::StringLiterals;

namespace krtek {
namespace {

Q_LOGGING_CATEGORY(log, "krtek.texts")

constexpr auto folder = ":/krtek/locales/"_L1;

CatalogFile load(const QString &language, const QString &domain) {
    if (language == QLatin1StringView(sourceLanguage))
        return {};
    QFile file(folder + language + u'/' + domain + u".po"_s);
    QString error;
    if (file.open(QIODevice::ReadOnly)) {
        if (const auto parsed = CatalogFile::parse(file.readAll(), &error))
            return *parsed;
    } else {
        error = file.errorString();
    }
    qCCritical(log).noquote() << "Can't use" << file.fileName() << "because" << error;
    return {};
}

} // namespace

Catalog::Catalog(QObject *parent)
    : QObject(parent), m_language{.code = QString::fromLatin1(sourceLanguage),
                                  .locale = QString::fromLatin1(sourceLanguage)} {}

void Catalog::setLanguage(const QString &preferred) {
    const auto chosen = chooseLanguage(preferred, QLocale::system().uiLanguages(),
                                       QDir(folder).entryList(QDir::Dirs));
    if (chosen == m_language)
        return;
    if (chosen.code != m_language.code) {
        m_ownMessages = load(chosen.code, u"krtek"_s);
        m_messages = load(chosen.code, u"messages"_s);
        m_locations = load(chosen.code, u"relay-locations"_s);
    }
    m_language = chosen;
    emit languageChanged();
}

QString Catalog::text(const Message &message, const TextArguments &arguments) const {
    return formatText(
        translation(QString::fromUtf8(message.context()), QString::fromUtf8(message.id())),
        arguments);
}

QString Catalog::plural(const PluralMessage &message, qint64 number,
                        const TextArguments &arguments) const {
    const QString text =
        pluralTranslation(QString::fromUtf8(message.context()), QString::fromUtf8(message.one()),
                          QString::fromUtf8(message.many()), number);
    return formatText(text, arguments.isEmpty() ? TextArguments(QVariantList{number}) : arguments);
}

QString Catalog::styled(const Message &message, const TextArguments &arguments) const {
    return formatStyledText(
        translation(QString::fromUtf8(message.context()), QString::fromUtf8(message.id())),
        arguments);
}

QString Catalog::location(const QString &englishName) const {
    return m_locations.translations({}, englishName).value(0, englishName);
}

const CatalogFile *Catalog::fileWith(const QString &context, const QString &id) const {
    for (const CatalogFile *file : {&m_ownMessages, &m_messages}) {
        if (!file->translations(context, id).isEmpty())
            return file;
    }
    return nullptr;
}

QString Catalog::translation(const QString &context, const QString &id) const {
    const CatalogFile *file = fileWith(context, id);
    const QString text = file ? file->translations(context, id).value(0) : QString();
    return text.isEmpty() ? id : text;
}

QString Catalog::pluralTranslation(const QString &context, const QString &one, const QString &many,
                                   qint64 number) const {
    // Each file has a rule of its own for which form a number takes.
    if (const CatalogFile *file = fileWith(context, one)) {
        const QString text =
            file->translations(context, one).value(file->pluralRule().form(number));
        if (!text.isEmpty())
            return text;
    }
    return number == 1 ? one : many;
}

} // namespace krtek

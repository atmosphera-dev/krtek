// SPDX-License-Identifier: GPL-3.0-or-later
#include "catalog-file.h"

#include <QStringDecoder>

#include <algorithm>

using namespace Qt::StringLiterals;

namespace krtek {
namespace {

QString key(const QString &context, const QString &id) {
    return context.isEmpty() ? id : context + u'\x04' + id;
}

// The text between the quotes at both ends, or nothing if they are missing.
std::optional<QString> unquoted(QStringView quoted) {
    if (quoted.size() < 2 || !quoted.startsWith(u'"') || !quoted.endsWith(u'"'))
        return std::nullopt;
    const QStringView inside = quoted.sliced(1, quoted.size() - 2);
    QString text;
    text.reserve(inside.size());
    for (qsizetype i = 0; i < inside.size(); ++i) {
        if (inside[i] == u'"')
            return std::nullopt;
        if (inside[i] != u'\\') {
            text += inside[i];
            continue;
        }
        if (++i == inside.size())
            return std::nullopt;
        switch (inside[i].unicode()) {
        case u'n':
            text += u'\n';
            break;
        case u't':
            text += u'\t';
            break;
        case u'r':
            text += u'\r';
            break;
        default:
            text += inside[i];
        }
    }
    return text;
}

struct Entry {
    QString context;
    std::optional<QString> id;
    QString plural;
    QStringList translations;
};

// The text that a line starts, such as msgid or msgstr[1], or null for a line that starts none.
QString *startText(Entry &entry, QStringView keyword) {
    if (keyword == u"msgctxt")
        return &entry.context;
    if (keyword == u"msgid")
        return &entry.id.emplace();
    if (keyword == u"msgid_plural")
        return &entry.plural;
    if (keyword == u"msgstr")
        keyword = u"msgstr[0]";
    if (keyword.startsWith(u"msgstr[") && keyword.endsWith(u']')) {
        bool isNumber = false;
        const int form = keyword.sliced(7).chopped(1).toInt(&isNumber);
        if (isNumber && form == entry.translations.size())
            return &entry.translations.emplaceBack();
    }
    return nullptr;
}

std::optional<QStringView> headerField(QStringView header, QStringView name) {
    for (const auto line : header.split(u'\n')) {
        const qsizetype colon = line.indexOf(u':');
        if (colon > 0 && line.first(colon).trimmed().compare(name, Qt::CaseInsensitive) == 0)
            return line.sliced(colon + 1).trimmed();
    }
    return std::nullopt;
}

} // namespace

std::optional<CatalogFile> CatalogFile::parse(const QByteArray &contents, QString *error) {
    const auto fail = [error](const QString &reason) {
        *error = reason;
        return std::nullopt;
    };

    QStringDecoder decode(QStringDecoder::Utf8);
    const QString source = decode(contents);
    if (decode.hasError())
        return fail(u"it is not UTF-8"_s);

    CatalogFile file;
    Entry entry;
    QString *current = nullptr;
    const auto finishEntry = [&] {
        if (entry.id && !entry.translations.isEmpty())
            file.m_texts.insert(key(entry.context, *entry.id), entry.translations);
        entry = {};
    };

    int number = 0;
    for (const auto rawLine : QStringView(source).split(u'\n')) {
        ++number;
        const auto line = rawLine.trimmed();
        if (line.isEmpty() || line.startsWith(u'#'))
            continue;
        const auto wrongLine = [&] { return fail(u"line %1 is wrong"_s.arg(number)); };

        QStringView quoted = line;
        if (!line.startsWith(u'"')) {
            const qsizetype space = line.indexOf(u' ');
            if (space < 0)
                return wrongLine();
            const auto keyword = line.first(space);
            // The translations are the last part of an entry.
            if (!entry.translations.isEmpty() && (keyword == u"msgctxt" || keyword == u"msgid"))
                finishEntry();
            current = startText(entry, keyword);
            quoted = line.sliced(space + 1).trimmed();
        }
        const auto text = unquoted(quoted);
        if (!current || !text)
            return wrongLine();
        current->append(*text);
    }
    finishEntry();

    const QString header = file.m_texts.take(QString()).value(0);
    if (header.isEmpty())
        return fail(u"it has no header"_s);
    if (const auto forms = headerField(header, u"Plural-Forms")) {
        const auto rule = PluralRule::parse(*forms);
        if (!rule)
            return fail(u"it has a wrong rule for plurals"_s);
        file.m_pluralRule = *rule;
    }
    return file;
}

QStringList CatalogFile::translations(const QString &context, const QString &id) const {
    const QStringList forms = m_texts.value(key(context, id));
    const bool translated =
        std::ranges::any_of(forms, [](const QString &form) { return !form.isEmpty(); });
    return translated ? forms : QStringList();
}

} // namespace krtek

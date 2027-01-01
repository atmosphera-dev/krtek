// SPDX-License-Identifier: GPL-3.0-or-later
#include "tr.h"

#include <QJSValue>
#include <QTextBoundaryFinder>

namespace krtek::ui {
namespace {

qsizetype leadEnd(const QString &text) {
    QTextBoundaryFinder sentences(QTextBoundaryFinder::Sentence, text);
    const auto end = sentences.toNextBoundary();
    return end > 0 ? end : text.size();
}

TextArguments fromQml(const QVariant &value) {
    const QVariant plain = value.metaType() == QMetaType::fromType<QJSValue>()
                               ? value.value<QJSValue>().toVariant()
                               : value;
    return plain.typeId() == QMetaType::QVariantList ? TextArguments(plain.toList())
                                                     : TextArguments(plain.toMap());
}

} // namespace

QString Texts::text(const QString &context, const QString &id, const QVariant &arguments) const {
    return formatText(translation(context, id), fromQml(arguments));
}

QString Texts::plural(const QString &context, const QString &one, const QString &many, int number,
                      const QVariant &arguments) const {
    const QString text = m_catalog     ? m_catalog->pluralTranslation(context, one, many, number)
                         : number == 1 ? one
                                       : many;
    const auto given = fromQml(arguments);
    return formatText(text, given.isEmpty() ? TextArguments(QVariantList{number}) : given);
}

QString Texts::styled(const QString &context, const QString &id, const QVariant &arguments) const {
    return formatStyledText(translation(context, id), fromQml(arguments));
}

QString Texts::emphasized(const QString &styled) const {
    return emphasizeBold(styled);
}

QStringList Texts::separateLead(QStringList paragraphs, int paragraph) const {
    if (paragraph < 0 || paragraph >= paragraphs.size())
        return paragraphs;
    const auto text = paragraphs.at(paragraph);
    const auto end = leadEnd(text);
    if (end < text.size()) {
        paragraphs[paragraph] = text.left(end).trimmed();
        paragraphs.insert(paragraph + 1, text.mid(end).trimmed());
    }
    return paragraphs;
}

int Texts::lineOf(const QStringList &texts, int separated, int text) const {
    const bool isMoved = separated >= 0 && text >= separated;
    return isMoved ? text + int(separateLead(texts, separated).size() - texts.size()) : text;
}

QStringList Texts::separateLastSentence(const QString &text) const {
    QTextBoundaryFinder sentences(QTextBoundaryFinder::Sentence, text);
    sentences.toEnd();
    const auto start = sentences.toPreviousBoundary();
    if (start <= 0)
        return {text, {}};
    return {text.left(start).trimmed(), text.mid(start).trimmed()};
}

QString Texts::boldLead(const QString &plain) const {
    const auto end = leadEnd(plain);
    return QStringLiteral("<b>") + plain.left(end).toHtmlEscaped() + QStringLiteral("</b>") +
           plain.mid(end).toHtmlEscaped();
}

int Texts::leadLength(const QString &plain) const {
    return int(leadEnd(plain));
}

QString Texts::emphasizeAfterLead(const QString &plain) const {
    const auto end = leadEnd(plain);
    if (end == plain.size())
        return plain.toHtmlEscaped();
    return plain.left(end).toHtmlEscaped() +
           emphasizeBold(QStringLiteral("<b>") + plain.mid(end).toHtmlEscaped() +
                         QStringLiteral("</b>"));
}

QString Texts::translation(const QString &context, const QString &id) const {
    return m_catalog ? m_catalog->translation(context, id) : id;
}

Tr::Tr(QObject *parent) : QObject(parent), m_texts(new Texts(this)) {}

void Tr::setCatalog(const Catalog *catalog) {
    if (m_catalog)
        disconnect(m_catalog, nullptr, this, nullptr);
    m_catalog = catalog;
    m_texts->setCatalog(catalog);
    if (catalog)
        connect(catalog, &Catalog::languageChanged, this, &Tr::nowChanged);
    emit nowChanged();
}

} // namespace krtek::ui

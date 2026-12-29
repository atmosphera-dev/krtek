// SPDX-License-Identifier: GPL-3.0-or-later
#include "marked-words.h"

#include <QTextBlock>
#include <QTextDocument>

using namespace Qt::StringLiterals;

namespace krtek::ui {
namespace {

QVariantList wordsOf(const QTextDocument &document) {
    QVariantList words;
    QVariantList word;
    const auto endWord = [&] {
        if (!word.isEmpty())
            words << QVariant(std::exchange(word, {}));
    };
    for (auto block = document.begin(); block != document.end(); block = block.next()) {
        for (auto it = block.begin(); !it.atEnd(); ++it) {
            const bool isStrong = it.fragment().charFormat().fontWeight() >= QFont::DemiBold;
            const QStringList parts = it.fragment().text().split(u' ');
            for (qsizetype i = 0; i < parts.size(); ++i) {
                if (i > 0)
                    endWord();
                if (!parts[i].isEmpty())
                    word << QVariantMap{{u"text"_s, parts[i]}, {u"strong"_s, isStrong}};
            }
        }
        endWord();
    }
    return words;
}

} // namespace

void MarkedWords::setMarked(const QString &marked) {
    if (m_marked == marked)
        return;
    m_marked = marked;
    QTextDocument document;
    document.setHtml(marked);
    m_words = wordsOf(document);
    m_text = document.toPlainText();
    emit changed();
}

} // namespace krtek::ui

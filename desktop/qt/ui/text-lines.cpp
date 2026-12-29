// SPDX-License-Identifier: GPL-3.0-or-later
#include "text-lines.h"

#include <QTextBlock>
#include <QTextCursor>
#include <QTextDocument>

namespace krtek::ui {

void TextLines::setDocument(QQuickTextDocument *document) {
    if (m_document == document)
        return;
    m_document = document;
    // Another text has no format.
    if (document)
        connect(document->textDocument(), &QTextDocument::contentsChanged, this,
                &TextLines::format);
    format();
    emit changed();
}

void TextLines::setHeight(qreal height) {
    if (m_height == height)
        return;
    m_height = height;
    format();
    emit changed();
}

void TextLines::format() {
    if (!m_document || m_height <= 0)
        return;
    QTextCursor cursor(m_document->textDocument());
    // The change calls this again, and then there is nothing left to do.
    if (cursor.blockFormat().lineHeightType() == QTextBlockFormat::FixedHeight &&
        cursor.blockFormat().lineHeight() == m_height)
        return;
    QTextBlockFormat lines;
    lines.setLineHeight(m_height, QTextBlockFormat::FixedHeight);
    cursor.select(QTextCursor::Document);
    cursor.mergeBlockFormat(lines);
}

} // namespace krtek::ui

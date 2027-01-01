// SPDX-License-Identifier: GPL-3.0-or-later
#include "text-lines.h"

#include <QTextBlock>
#include <QTextCursor>
#include <QTextDocument>

namespace krtek::ui {
namespace {

// Pasted lines come with a format of their own, so each one counts.
bool haveHeight(const QTextDocument &document, qreal height) {
    for (auto block = document.begin(); block != document.end(); block = block.next()) {
        const auto format = block.blockFormat();
        if (format.lineHeightType() != QTextBlockFormat::FixedHeight ||
            format.lineHeight() != height)
            return false;
    }
    return true;
}

} // namespace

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

void TextLines::forgetUndo() {
    if (m_document)
        m_document->textDocument()->clearUndoRedoStacks();
}

void TextLines::format() {
    if (!m_document || m_height <= 0)
        return;
    // The change calls this again, and then there is nothing left to do.
    if (haveHeight(*m_document->textDocument(), m_height))
        return;
    QTextBlockFormat lines;
    lines.setLineHeight(m_height, QTextBlockFormat::FixedHeight);
    QTextCursor cursor(m_document->textDocument());
    // Undone together with the text that brought the lines.
    cursor.joinPreviousEditBlock();
    cursor.select(QTextCursor::Document);
    cursor.mergeBlockFormat(lines);
    cursor.endEditBlock();
}

} // namespace krtek::ui

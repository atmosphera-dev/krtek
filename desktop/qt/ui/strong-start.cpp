// SPDX-License-Identifier: GPL-3.0-or-later
#include "strong-start.h"

namespace krtek::ui {

void StrongStart::setOf(QQuickTextDocument *of) {
    if (m_of == of)
        return;
    m_of = of;
    setDocument(of ? of->textDocument() : nullptr);
    emit changed();
}

void StrongStart::setLength(int length) {
    if (m_length == length)
        return;
    m_length = length;
    rehighlight();
    emit changed();
}

void StrongStart::highlightBlock(const QString &text) {
    const auto rest = qBound(0, m_length - currentBlock().position(), int(text.size()));
    QTextCharFormat strong;
    strong.setFontWeight(QFont::DemiBold);
    setFormat(0, rest, strong);
}

} // namespace krtek::ui

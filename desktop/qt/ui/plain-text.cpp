// SPDX-License-Identifier: GPL-3.0-or-later
#include "plain-text.h"

#include <QTextDocumentFragment>

namespace krtek::ui {

void PlainText::setMarked(const QString &marked) {
    if (m_marked == marked)
        return;
    m_marked = marked;
    m_text = QTextDocumentFragment::fromHtml(marked)
                 .toPlainText()
                 .remove(QChar::ObjectReplacementCharacter)
                 .trimmed();
    emit changed();
}

} // namespace krtek::ui

// SPDX-License-Identifier: GPL-3.0-or-later
#include "grouping.h"

#include <QClipboard>
#include <QGuiApplication>

namespace krtek::ui {

namespace {

GroupedEdit editFrom(const GroupedText &grouped) {
    GroupedEdit edit;
    edit.value = grouped.value;
    edit.text = grouped.text;
    edit.caret = grouped.caret;
    return edit;
}

} // namespace

GroupedFormat Grouping::format() const {
    GroupedFormat format;
    format.allowsLetters = m_letters;
    format.separator = m_separator.isEmpty() ? u' ' : m_separator.front();
    format.maxLength = m_maxLength;
    format.endsWithSeparator = m_endsWithSeparator;
    return format;
}

GroupedEdit Grouping::typed(const QString &text, int caret) const {
    return editFrom(afterTyping(text, caret, format()));
}

GroupedEdit Grouping::erasedBefore(const QString &text, int caret) const {
    return editFrom(afterBackspace(text, caret, format()));
}

GroupedEdit Grouping::erasedAfter(const QString &text, int caret) const {
    return editFrom(afterDelete(text, caret, format()));
}

QString PastedText::severalLines() const {
    const QString text = QGuiApplication::clipboard()->text();
    const QString trimmed = text.trimmed();
    return trimmed.contains(u'\n') || trimmed.contains(u'\r') ? text : QString();
}

} // namespace krtek::ui

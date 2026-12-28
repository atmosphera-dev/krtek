// SPDX-License-Identifier: GPL-3.0-or-later
#include "grouped-text.h"

namespace krtek {

namespace {

bool isAllowed(QChar character, const GroupedFormat &format) {
    return (character >= u'0' && character <= u'9') ||
           (format.allowsLetters && character >= u'A' && character <= u'Z');
}

// `beforeCaret` is the part of the value in front of the caret.
GroupedText withCaretAfter(const QString &beforeCaret, const QString &value,
                           const GroupedFormat &format) {
    GroupedFormat withSeparator = format;
    withSeparator.endsWithSeparator = true;
    const QString text = grouped(value, format);
    const auto caret = grouped(beforeCaret, withSeparator).size();
    return {value, text, static_cast<int>(qMin(caret, text.size()))};
}

} // namespace

QString ungrouped(const QString &text, const GroupedFormat &format) {
    QString value;
    for (const QChar character : format.allowsLetters ? text.toUpper() : text) {
        if (isAllowed(character, format))
            value += character;
    }
    return value;
}

QString grouped(const QString &value, const GroupedFormat &format) {
    QString text;
    for (qsizetype i = 0; i < value.size(); ++i) {
        if (i > 0 && i % format.groupLength == 0)
            text += format.separator;
        text += value[i];
    }
    const bool isFullGroup = !value.isEmpty() && value.size() % format.groupLength == 0;
    const bool fitsMore = format.maxLength == 0 || value.size() < format.maxLength;
    if (format.endsWithSeparator && isFullGroup && fitsMore)
        text += format.separator;
    return text;
}

GroupedText afterTyping(const QString &text, int caret, const GroupedFormat &format) {
    QString before = ungrouped(text.first(caret), format);
    const QString after = ungrouped(text.sliced(caret), format);
    if (format.maxLength > 0)
        before.truncate(qMax(format.maxLength - after.size(), 0));
    return withCaretAfter(before, before + after, format);
}

GroupedText afterBackspace(const QString &text, int caret, const GroupedFormat &format) {
    const QString before = ungrouped(text.first(caret), format);
    const QString after = ungrouped(text.sliced(caret), format);
    if (before.isEmpty())
        return withCaretAfter(before, after, format);
    GroupedText result = withCaretAfter(before, before.chopped(1) + after, format);
    // In front of a separator, and not behind it.
    GroupedFormat plain = format;
    plain.endsWithSeparator = false;
    const auto position = grouped(before, plain).size() - 1;
    result.caret = static_cast<int>(qMin(position, result.text.size()));
    return result;
}

GroupedText afterDelete(const QString &text, int caret, const GroupedFormat &format) {
    const QString before = ungrouped(text.first(caret), format);
    return withCaretAfter(before, before + ungrouped(text.sliced(caret), format).mid(1), format);
}

} // namespace krtek

// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QChar>
#include <QString>

namespace krtek {

// How an account number or a voucher code is shown while it is typed: "1234 5678 9".
struct GroupedFormat {
    bool allowsLetters = false; // They become upper case.
    QChar separator = u' ';
    int groupLength = 4;
    int maxLength = 0;              // Of the value. 0 is any length.
    bool endsWithSeparator = false; // After a full group, as long as more fits.
};

struct GroupedText {
    QString value; // Without separators.
    QString text;
    int caret = 0; // In the text.

    bool operator==(const GroupedText &) const = default;
};

// Only what is allowed in the value.
QString ungrouped(const QString &text, const GroupedFormat &format);
QString grouped(const QString &value, const GroupedFormat &format);

// What to show after typing or pasting: `text` and `caret` are those of the field by then. Of what is
// new, only as much is taken as fits. The rest stays as it is.
GroupedText afterTyping(const QString &text, int caret, const GroupedFormat &format);

// What to show after Backspace and Delete, without a selection. They skip a separator.
GroupedText afterBackspace(const QString &text, int caret, const GroupedFormat &format);
GroupedText afterDelete(const QString &text, int caret, const GroupedFormat &format);

} // namespace krtek

// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QStringList>

class QQuickWindow;

// Whether these words are in what is said, and not only as a part of other words.
bool saysWords(const QString &said, const QString &words);

// The texts in a window that a screen reader is not told about, by the text itself or by the control that it
// belongs to. Pictures and what is hidden don't count.
QStringList unheardTexts(QQuickWindow &window);

// The texts that are read twice: by themselves, and as the name or description of the control that they are in or
// beside.
QStringList textsHeardTwice(QQuickWindow &window);

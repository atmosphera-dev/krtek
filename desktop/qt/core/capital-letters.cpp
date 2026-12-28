// SPDX-License-Identifier: GPL-3.0-or-later
#include "capital-letters.h"

#include <QStringList>

namespace krtek {

QString withCapital(const QString &text) {
    return text.left(1).toUpper() + text.sliced(qMin(1, text.size()));
}

QString deviceNameText(const QString &name) {
    QStringList words = name.split(u' ');
    for (auto &word : words)
        word = withCapital(word);
    return words.join(u' ');
}

} // namespace krtek

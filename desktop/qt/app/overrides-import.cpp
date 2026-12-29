// SPDX-License-Identifier: GPL-3.0-or-later
#include "overrides-import.h"

#include <QFile>

namespace krtek::app {

OverridesImport::OverridesImport(MullvadSettings &settings, QObject *parent)
    : QObject(parent), m_settings(settings) {}

void OverridesImport::setText(const QString &text) {
    m_isSubmitted = false;
    if (text == m_text)
        return;
    m_text = text;
    emit textChanged();
}

void OverridesImport::submit() {
    m_isSubmitted = !m_text.isEmpty();
}

bool OverridesImport::takeSubmitted() {
    return std::exchange(m_isSubmitted, false);
}

OverridesImport::Saved OverridesImport::importText() {
    return m_settings.importOverrides(m_text).then(this, [this, sent = m_text](bool worked) {
        if (worked && m_text == sent)
            setText({});
        return worked;
    });
}

OverridesImport::Saved OverridesImport::importFile(const QString &path) {
    QFile file(path);
    if (!file.open(QFile::ReadOnly))
        return QtFuture::makeReadyValueFuture(false);
    return m_settings.importOverrides(QString::fromUtf8(file.readAll()));
}

} // namespace krtek::app

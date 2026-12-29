// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "mullvad-settings.h"

namespace krtek::app {

// Imports other addresses for Mullvad's servers. It keeps the text that the user has typed, also when they
// leave its page or when the service didn't take it.
class OverridesImport : public QObject {
    Q_OBJECT

public:
    using Saved = MullvadSettings::Saved;

    explicit OverridesImport(MullvadSettings &settings, QObject *parent = nullptr);

    const QString &text() const { return m_text; }
    void setText(const QString &text);
    // The page that the user comes back to imports the text, and shows how it went.
    void submit();
    // Whether there is one to import. Only once.
    bool takeSubmitted();

    // Forgets the text once the service has it.
    Saved importText();
    Saved importFile(const QString &path);
    void clear() { m_settings.clearOverrides(); }

signals:
    void textChanged();

private:
    MullvadSettings &m_settings;
    QString m_text;
    bool m_isSubmitted = false;
};

} // namespace krtek::app

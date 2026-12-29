// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "session.h"

#include <qqmlregistration.h>

namespace krtek::app {

// "User interface settings" and "Select language": what is stored in the app itself.
class InterfaceController : public QObject {
    Q_OBJECT
    QML_ELEMENT
    QML_UNCREATABLE("C++ makes it")
    Q_PROPERTY(bool notifies READ notifies NOTIFY changed)
    Q_PROPERTY(bool hasPlainIcon READ hasPlainIcon NOTIFY changed)
    Q_PROPERTY(bool startsMinimized READ startsMinimized NOTIFY changed)
    // Only for a window of its own.
    Q_PROPERTY(bool canStartMinimized READ canStartMinimized NOTIFY changed)
    Q_PROPERTY(QStringList languages READ languages NOTIFY changed)
    Q_PROPERTY(int language READ language NOTIFY changed)
    Q_PROPERTY(QString languageName READ languageName NOTIFY changed)

public:
    explicit InterfaceController(Session &session);

    bool notifies() const { return values().enableSystemNotifications; }
    bool hasPlainIcon() const { return values().monochromaticIcon; }
    bool startsMinimized() const { return values().startMinimized; }
    bool canStartMinimized() const { return values().unpinnedWindow; }
    QStringList languages() const;
    int language() const;
    QString languageName() const { return languages().value(language()); }

    Q_INVOKABLE void setNotifies(bool on);
    Q_INVOKABLE void setPlainIcon(bool on);
    Q_INVOKABLE void setStartsMinimized(bool on);
    Q_INVOKABLE void openLanguages() { m_session.navigation.push(Route::SelectLanguage); }
    // At once, everywhere in the app.
    Q_INVOKABLE void chooseLanguage(int position);

signals:
    void changed();

private:
    const PreferenceValues &values() const { return m_session.preferences.values(); }

    Session &m_session;
};

} // namespace krtek::app

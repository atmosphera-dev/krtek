// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "session.h"
#include "settings/overrides-page.h"

#include <qqmlregistration.h>

namespace krtek::app {

// "Server IP override".
class OverridesController : public QObject {
    Q_OBJECT
    QML_ELEMENT
    QML_UNCREATABLE("C++ makes it")
    Q_PROPERTY(krtek::settings::OverridesPage state READ state NOTIFY changed)
    // Whether the question about clearing them is on the screen.
    Q_PROPERTY(bool asksToClear READ asksToClear NOTIFY changed)

public:
    explicit OverridesController(Session &session);

    const settings::OverridesPage &state() const { return m_state; }
    bool asksToClear() const { return m_asksToClear; }

    Q_INVOKABLE void openText();
    Q_INVOKABLE void chooseFile();
    // The answer of a dialog that the page has opened itself.
    Q_INVOKABLE void takeFile(const QUrl &file) { importFile(file.toLocalFile()); }
    Q_INVOKABLE void askToClear() { ask(true); }
    Q_INVOKABLE void keep() { ask(false); }
    Q_INVOKABLE void clear();

signals:
    void changed();
    // There is no portal, so the page has to open Qt's dialog.
    void fileDialogNeeded();

private:
    void ask(bool asks);
    void importFile(const QString &path);
    // Shows the result when it is there, for some time.
    void showResultOf(const OverridesImport::Saved &saved, const QString &fileName);
    void setResult(const std::optional<settings::ImportResult> &result);
    void update();

    Session &m_session;
    settings::OverridesPage m_state;
    std::optional<settings::ImportResult> m_result;
    QTimer m_resultTime;
    bool m_asksToClear = false;
};

// "Import via text".
class OverridesTextController : public QObject {
    Q_OBJECT
    QML_ELEMENT
    QML_UNCREATABLE("C++ makes it")
    Q_PROPERTY(QString text READ text NOTIFY changed)

public:
    explicit OverridesTextController(Session &session);

    const QString &text() const { return m_session.overridesImport.text(); }

    Q_INVOKABLE void setText(const QString &text) { m_session.overridesImport.setText(text); }
    // Goes back, where it is imported.
    Q_INVOKABLE void save();

signals:
    void changed();

private:
    Session &m_session;
};

} // namespace krtek::app

// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QObject>
#include <QStringList>

namespace krtek::networks {

// "Delete this?", for a rule or the tunnel, named by a key. It stays open to say why something could not
// be deleted, and never shows again for what is deleted already: the settings can come a moment later
// than the answer, and until then the row with its button is still there.
class DeletionQuestion : public QObject {
    Q_OBJECT

public:
    using QObject::QObject;

    bool isOpen() const { return m_isOpen; }
    // What it is about. Stays when it closes, so that its text doesn't change while it fades away.
    const QString &key() const { return m_key; }
    // The last answer was tried and did not work.
    bool hasFailed() const { return m_hasFailed; }
    bool isDeleted(const QString &key) const { return m_deleted.contains(key); }

    void ask(const QString &key);
    void cancel();
    // The user has agreed. True if it can be tried now, and then `finish()` has to follow.
    bool confirm();
    void finish(bool isDeleted);
    // What there is by now. Something with the same key can come back later, and then it can be deleted.
    void setExisting(const QStringList &keys);

signals:
    void changed();
    // It has closed because it was deleted.
    void deleted();

private:
    void close();

    QString m_key;
    QString m_confirmed; // what is being deleted
    // It is gone from the settings, although the answer isn't here yet.
    bool m_isGone = false;
    QStringList m_deleted; // and still in the settings
    bool m_isOpen = false;
    bool m_hasFailed = false;
};

} // namespace krtek::networks

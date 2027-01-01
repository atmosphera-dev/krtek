// SPDX-License-Identifier: GPL-3.0-or-later
// The log of the app, with the names and the format of the Electron app: `krtek-problem-report` looks for it.
#pragma once

#include <QDateTime>
#include <QFile>

namespace krtek {

// "[2026-12-28 10:00:00.000][info] text"
QString logLine(QtMsgType type, const QDateTime &time, const QString &text);

// What Krtek says, but not what is only for whoever works on it. Of others, for example Qt, only what goes
// wrong: the rest can tell what the user types.
bool belongsInLogFile(QtMsgType type, const QString &category);

// The app never writes an account number or a key. This also holds for what it passes on, such as the error
// messages of the service.
QString withoutSecrets(const QString &text);

// Keeps the file as `<name>.old.log`, in place of the one before.
void backUpLog(const QString &path);
// The same for a file that nobody writes any more. The next time, the old one goes too.
void rotateOrDelete(const QString &path);

// The log from one start of the app to its end. Those of the last run and of older versions make place.
class LogFile {
public:
    // Creates the folder. `isOpen` is false if that isn't possible, and then nothing is written.
    explicit LogFile(const QString &folder);

    bool isOpen() const { return m_file.isOpen(); }
    // Why there is no file. Empty if there is one.
    QString problem() const { return m_problem; }
    void write(const QString &line);

private:
    QFile m_file;
    QString m_problem;
};

} // namespace krtek

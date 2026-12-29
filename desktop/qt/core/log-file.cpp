// SPDX-License-Identifier: GPL-3.0-or-later
#include "log-file.h"

#include <QDir>
#include <QFileInfo>
#include <QRegularExpression>

using namespace Qt::StringLiterals;

namespace krtek {
namespace {

QString levelName(QtMsgType type) {
    switch (type) {
    case QtDebugMsg:
        return u"debug"_s;
    case QtInfoMsg:
        return u"info"_s;
    case QtWarningMsg:
        return u"warning"_s;
    case QtCriticalMsg:
    case QtFatalMsg:
        break;
    }
    return u"error"_s;
}

QString backupPath(const QString &path) {
    const QFileInfo file(path);
    return file.path() + u'/' + file.completeBaseName() + u".old."_s + file.suffix();
}

} // namespace

QString logLine(QtMsgType type, const QDateTime &time, const QString &text) {
    return u"[%1][%2] %3"_s.arg(time.toString(u"yyyy-MM-dd HH:mm:ss.zzz"_s), levelName(type), text);
}

bool belongsInLogFile(QtMsgType type, const QString &category) {
    if (type == QtDebugMsg)
        return false;
    return type != QtInfoMsg || category.startsWith(u"krtek.");
}

QString withoutSecrets(const QString &text) {
    // Often written in groups of four.
    static const QRegularExpression accountNumber(
        uR"((?<!\d)\d{4}([ -]?)\d{4}\1\d{4}\1\d{4}(?!\d))"_s);
    // 32 bytes in Base64, as WireGuard writes them.
    static const QRegularExpression key(u"(?<![A-Za-z0-9+/])[A-Za-z0-9+/]{43}="_s);
    return QString(text)
        .replace(accountNumber, u"[REDACTED ACCOUNT NUMBER]"_s)
        .replace(key, u"[REDACTED KEY]"_s);
}

void backUpLog(const QString &path) {
    if (!QFile::exists(path))
        return;
    QFile::remove(backupPath(path));
    QFile::rename(path, backupPath(path));
}

void rotateOrDelete(const QString &path) {
    if (QFile::exists(path))
        backUpLog(path);
    else
        QFile::remove(backupPath(path));
}

LogFile::LogFile(const QString &folder) {
    QDir().mkpath(folder);
    const QDir logs(folder);
    // Of versions before, and of the window of the Electron app.
    for (const auto &name :
         {u"main.log"_s, u"renderer.log"_s, u"frontend.log"_s, u"frontend-renderer.log"_s})
        rotateOrDelete(logs.filePath(name));
    const QString path = logs.filePath(u"frontend-main.log"_s);
    backUpLog(path);
    m_file.setFileName(path);
    // Each line has to be there also if the app crashes after it.
    if (!m_file.open(QFile::WriteOnly | QFile::Truncate | QFile::Unbuffered))
        m_problem = m_file.errorString();
}

void LogFile::write(const QString &line) {
    if (isOpen())
        m_file.write(line.toUtf8() + '\n');
}

} // namespace krtek

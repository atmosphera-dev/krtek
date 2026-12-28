// SPDX-License-Identifier: GPL-3.0-or-later
#include "preferences-file.h"

#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QJsonDocument>
#include <QLoggingCategory>
#include <QSaveFile>
#include <QStandardPaths>

using namespace Qt::StringLiterals;

namespace krtek {
namespace {

Q_LOGGING_CATEGORY(log, "krtek.preferences")

// The first name that is still free: settings.unusable.json, settings.unusable-2.json, ...
QString nameToSetAside(const QFileInfo &file) {
    const QString start = file.path() + u'/' + file.completeBaseName() + u".unusable"_s;
    const QString end = u'.' + file.suffix();
    QString name = start + end;
    for (int number = 2; QFileInfo::exists(name); ++number)
        name = start + u'-' + QString::number(number) + end;
    return name;
}

} // namespace

PreferencesFile::State PreferencesFile::read() {
    m_contents = {};
    m_isUnusable = false;
    QFile file(m_path);
    if (!file.exists())
        return State::Missing;
    if (!file.open(QIODevice::ReadOnly)) {
        reject(file.errorString());
        return State::Unusable;
    }
    QJsonParseError error;
    const auto document = QJsonDocument::fromJson(file.readAll(), &error);
    if (!document.isObject()) {
        reject(error.error == QJsonParseError::NoError ? u"it is not an object"_s
                                                       : error.errorString());
        return State::Unusable;
    }
    m_contents = document.object();
    return State::Read;
}

void PreferencesFile::reject(const QString &reason) {
    qCCritical(log).noquote() << "Can't use" << m_path << "because" << reason;
    m_contents = {};
    m_isUnusable = true;
}

bool PreferencesFile::write(const QJsonObject &changed) {
    for (auto it = changed.begin(); it != changed.end(); ++it)
        m_contents.insert(it.key(), it.value());

    if (m_isUnusable && !setAside())
        return false;
    m_isUnusable = false;

    QDir().mkpath(QFileInfo(m_path).path());
    QSaveFile file(m_path);
    if (!file.open(QIODevice::WriteOnly) ||
        file.write(QJsonDocument(m_contents).toJson(QJsonDocument::Compact)) < 0 ||
        !file.commit()) {
        qCCritical(log).noquote() << "Can't write" << m_path << "because" << file.errorString();
        return false;
    }
    return true;
}

// Never writes over something that the user may still want to repair.
bool PreferencesFile::setAside() const {
    QFile file(m_path);
    const QString name = nameToSetAside(QFileInfo(m_path));
    if (!file.exists() || file.rename(name)) {
        qCWarning(log).noquote() << "The old file is now" << name;
        return true;
    }
    qCCritical(log).noquote() << "Can't rename" << m_path << "because" << file.errorString();
    return false;
}

QString preferencesFolder() {
    return QStandardPaths::writableLocation(QStandardPaths::GenericConfigLocation) + u"/Krtek"_s;
}

} // namespace krtek

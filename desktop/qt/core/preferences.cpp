// SPDX-License-Identifier: GPL-3.0-or-later
#include "preferences.h"

#include <QJsonArray>

#include <algorithm>
#include <optional>

using namespace Qt::StringLiterals;

namespace krtek {
namespace {

std::optional<QStringList> toTexts(const QJsonArray &array) {
    if (!std::ranges::all_of(array, [](const auto &value) { return value.isString(); }))
        return std::nullopt;
    QStringList texts;
    for (const auto &value : array)
        texts << value.toString();
    return texts;
}

bool take(const QJsonValue &value, bool &target) {
    target = value.toBool();
    return value.isBool();
}

bool take(const QJsonValue &value, QString &target) {
    target = value.toString();
    return value.isString();
}

bool take(const QJsonValue &value, QStringList &target) {
    const auto texts = value.isArray() ? toTexts(value.toArray()) : std::nullopt;
    target = texts.value_or(QStringList());
    return texts.has_value();
}

// All keys, for reading and writing. The names are those of the file.
template <typename Values, typename Visit> void forEachKey(Values &values, const Visit &visit) {
    visit(u"preferredLocale"_s, values.preferredLocale);
    visit(u"autoConnect"_s, values.autoConnect);
    visit(u"enableSystemNotifications"_s, values.enableSystemNotifications);
    visit(u"monochromaticIcon"_s, values.monochromaticIcon);
    visit(u"startMinimized"_s, values.startMinimized);
    visit(u"unpinnedWindow"_s, values.unpinnedWindow);
    visit(u"browsedForSplitTunnelingApplications"_s, values.browsedForSplitTunnelingApplications);
    visit(u"changelogDisplayedForVersion"_s, values.changelogDisplayedForVersion);
    visit(u"updateDismissedForVersion"_s, values.updateDismissedForVersion);
    visit(u"animateMap"_s, values.animateMap);
}

QJsonValue toJson(bool value) {
    return value;
}

QJsonValue toJson(const QString &value) {
    return value;
}

QJsonValue toJson(const QStringList &value) {
    return QJsonArray::fromStringList(value);
}

} // namespace

PreferenceValues readPreferences(const QJsonObject &contents, QString *problem) {
    PreferenceValues values;
    problem->clear();
    forEachKey(values, [&](const QString &key, auto &value) {
        if (contents.contains(key) && !take(contents.value(key), value))
            *problem = u"%1 has a value of the wrong type"_s.arg(key);
    });
    return problem->isEmpty() ? values : PreferenceValues();
}

QJsonObject writePreferences(const PreferenceValues &values) {
    QJsonObject contents;
    forEachKey(values,
               [&](const QString &key, const auto &value) { contents.insert(key, toJson(value)); });
    return contents;
}

bool opensWindowAtStart(const PreferenceValues &values) {
    return values.unpinnedWindow && !values.startMinimized;
}

Preferences::Preferences(const QString &path, QObject *parent) : QObject(parent), m_file(path) {
    switch (m_file.read()) {
    case PreferencesFile::State::Missing:
        m_file.write(writePreferences(m_values));
        break;
    case PreferencesFile::State::Read: {
        QString problem;
        m_values = readPreferences(m_file.contents(), &problem);
        if (!problem.isEmpty())
            m_file.reject(problem);
        break;
    }
    case PreferencesFile::State::Unusable:
        break;
    }
}

void Preferences::setValues(const PreferenceValues &values) {
    if (values == m_values)
        return;
    m_values = values;
    m_file.write(writePreferences(m_values));
    emit changed();
}

} // namespace krtek

// SPDX-License-Identifier: GPL-3.0-or-later
#include "desktop/desktop-entry.h"

#include <QDir>
#include <QFile>
#include <QHash>
#include <QSet>
#include <QStandardPaths>

#include <algorithm>
#include <utility>

using namespace Qt::StringLiterals;

namespace krtek::desktop {
namespace {

// `\s`, `\n`, `\t`, `\r` and `\\`. Everything else stays, for the rules of the key itself.
QString withoutEscapes(const QString &value) {
    static const QHash<QChar, QChar> escapes{
        {u's', u' '}, {u'n', u'\n'}, {u't', u'\t'}, {u'r', u'\r'}, {u'\\', u'\\'}};
    QString text;
    for (qsizetype i = 0; i < value.size(); ++i) {
        const bool isEscape =
            value[i] == u'\\' && i + 1 < value.size() && escapes.contains(value[i + 1]);
        text += isEscape ? escapes[value[++i]] : value[i];
    }
    return text;
}

QStringList toList(const QString &value) {
    return value.split(u';', Qt::SkipEmptyParts);
}

// The keys of the main group, with those in this language in place of the others.
QHash<QString, QString> mainKeys(const QByteArray &contents, const QString &language) {
    QHash<QString, QString> plain;
    QHash<QString, QString> translated;
    bool isInGroup = false;
    const auto lines = QString::fromUtf8(contents).split(u'\n');
    for (const auto &rawLine : lines) {
        const QString line = rawLine.trimmed();
        if (line.startsWith(u'[') && line.endsWith(u']')) {
            if (isInGroup)
                break;
            isInGroup = line == u"[Desktop Entry]";
            continue;
        }
        const auto sign = line.indexOf(u'=');
        if (!isInGroup || line.startsWith(u'#') || sign < 1)
            continue;
        const QString key = line.first(sign).trimmed();
        const QString value = line.sliced(sign + 1).trimmed();
        const auto bracket = key.indexOf(u'[');
        if (bracket < 0) {
            if (!plain.contains(key))
                plain.insert(key, value);
        } else if (key.sliced(bracket) == u'[' + language + u']') {
            translated.insert(key.first(bracket).trimmed(), value);
        }
    }
    plain.insert(translated);
    return plain;
}

void findIn(const QString &folder, const QString &prefix, QSet<QString> &ids, QStringList &paths,
            QSet<QString> &visited) {
    // A link can lead back to where it is.
    const QString realPath = QDir(folder).canonicalPath();
    if (realPath.isEmpty() || visited.contains(realPath))
        return;
    visited.insert(realPath);
    const auto items =
        QDir(folder).entryInfoList(QDir::Files | QDir::Dirs | QDir::NoDotAndDotDot, QDir::Name);
    for (const auto &item : items) {
        const QString id = prefix + item.fileName();
        if (item.isDir()) {
            findIn(item.filePath(), id + u'-', ids, paths, visited);
        } else if (item.fileName().endsWith(u".desktop") && !ids.contains(id)) {
            ids.insert(id);
            paths << item.filePath();
        }
    }
}

// %c and %k stand for the name and the file of the entry, %i for its icon with an option in front. Those
// such as %U stand for files, and there are none, so their argument goes. Two percent signs are one.
QStringList withPlaceholdersFilled(const QString &argument, const EntryValues &entry) {
    if (argument == u"%i")
        return entry.icon.isEmpty() ? QStringList() : QStringList{u"--icon"_s, entry.icon};
    const QHash<QChar, QString> values{{u'c', entry.name}, {u'k', entry.path}, {u'%', u"%"_s}};
    QString text;
    for (qsizetype i = 0; i < argument.size(); ++i) {
        const bool isPlaceholder = argument[i] == u'%' && i + 1 < argument.size();
        const QChar code = isPlaceholder ? argument[i + 1] : QChar();
        if (u"dDfFimnNuUv"_s.contains(code))
            return {};
        const auto value = values.constFind(code);
        if (value == values.cend()) {
            text += argument[i];
        } else {
            text += *value;
            ++i;
        }
    }
    return {text};
}

} // namespace

std::optional<DesktopEntry> parseDesktopEntry(const QByteArray &contents, const QString &language) {
    const auto keys = mainKeys(contents, language);
    if (!keys.contains(u"Name"_s) || !keys.contains(u"Type"_s))
        return {};
    const auto text = [&keys](const QString &key) { return withoutEscapes(keys.value(key)); };
    const auto isTrue = [&keys](const QString &key) { return keys.value(key) == u"true"; };
    DesktopEntry entry{.name = text(u"Name"_s),
                       .type = text(u"Type"_s),
                       .icon = text(u"Icon"_s),
                       .exec = {},
                       .isHidden = isTrue(u"Hidden"_s) || isTrue(u"NoDisplay"_s),
                       .isInTerminal = isTrue(u"Terminal"_s),
                       .onlyShowIn = {},
                       .notShowIn = toList(text(u"NotShowIn"_s))};
    if (keys.contains(u"Exec"_s))
        entry.exec = text(u"Exec"_s);
    if (keys.contains(u"OnlyShowIn"_s))
        entry.onlyShowIn = toList(text(u"OnlyShowIn"_s));
    return entry;
}

std::optional<DesktopEntry> readDesktopEntry(const QString &path, const QString &language) {
    QFile file(path);
    if (!file.open(QFile::ReadOnly))
        return {};
    return parseDesktopEntry(file.readAll(), language);
}

QStringList dataFolders() {
    const QString shared = qEnvironmentVariable("XDG_DATA_DIRS");
    return QStringList{QStandardPaths::writableLocation(QStandardPaths::GenericDataLocation)} +
           (shared.isEmpty() ? u"/usr/local/share:/usr/share"_s : shared)
               .split(u':', Qt::SkipEmptyParts);
}

QStringList findDesktopFiles(const QStringList &dataFolders) {
    QStringList paths;
    QSet<QString> ids;
    for (const auto &folder : dataFolders) {
        QSet<QString> visited;
        findIn(QDir(folder).filePath(u"applications"_s), {}, ids, paths, visited);
    }
    return paths;
}

bool isInMenu(const DesktopEntry &entry, const QStringList &desktops) {
    const auto isOneOf = [&desktops](const QStringList &names) {
        return std::ranges::any_of(names,
                                   [&](const QString &name) { return desktops.contains(name); });
    };
    return entry.type == u"Application" && entry.exec && !entry.isHidden && !entry.isInTerminal &&
           !isOneOf(entry.notShowIn) && (!entry.onlyShowIn || isOneOf(*entry.onlyShowIn));
}

QStringList currentDesktops() {
    return qEnvironmentVariable("XDG_CURRENT_DESKTOP").split(u':', Qt::SkipEmptyParts);
}

// As a shell does it with spaces, quotes and backslashes, and nothing else that a shell knows.
std::optional<QStringList> splitExec(const QString &exec, const EntryValues &entry) {
    QStringList arguments;
    QString argument;
    bool hasArgument = false;
    QChar quote;
    for (qsizetype i = 0; i < exec.size(); ++i) {
        const QChar character = exec[i];
        if (character == u'\\' && quote != u'\'' && i + 1 < exec.size()) {
            // In quotes it only takes away the meaning of what has one there.
            if (!quote.isNull() && !u"\"`$\\"_s.contains(exec[i + 1]))
                argument += character;
            argument += exec[++i];
            hasArgument = true;
        } else if (!quote.isNull() ? character == quote : character == u'"' || character == u'\'') {
            quote = quote.isNull() ? character : QChar();
            hasArgument = true;
        } else if (quote.isNull() && character.isSpace()) {
            if (std::exchange(hasArgument, false))
                arguments << std::exchange(argument, {});
        } else {
            argument += character;
            hasArgument = true;
        }
    }
    if (!quote.isNull())
        return {};
    if (hasArgument)
        arguments << argument;

    QStringList command;
    for (const auto &each : std::as_const(arguments))
        command << withPlaceholdersFilled(each, entry);
    return command.isEmpty() || command.first().isEmpty() ? std::nullopt : std::optional(command);
}

} // namespace krtek::desktop

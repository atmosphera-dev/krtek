// SPDX-License-Identifier: GPL-3.0-or-later
// The rows and texts of the page with the apps that can be started outside of the tunnel.
#pragma once

#include "catalog.h"
#include "desktop/app-list.h"

#include <QUrl>

namespace krtek::desktop {

struct AppRow {
    Q_GADGET
    Q_PROPERTY(QString key MEMBER key)
    Q_PROPERTY(QString name MEMBER name)
    Q_PROPERTY(QUrl picture MEMBER picture)
    Q_PROPERTY(bool hasWarning MEMBER hasWarning)
    Q_PROPERTY(bool isDimmed MEMBER isDimmed)

public:
    QString key{};
    QString name{};
    QUrl picture{};
    bool hasWarning = false;
    bool isDimmed = false; // it can't be started from here, and says why

    bool operator==(const AppRow &) const = default;
};

struct SplitTunnelingState {
    std::optional<QList<App>> apps{}; // missing while they are read
    bool isSupported = true;
    QString search{};
};

struct SplitTunnelingPage {
    Q_GADGET
    Q_PROPERTY(QString title MEMBER title)
    Q_PROPERTY(bool isSupported MEMBER isSupported)
    Q_PROPERTY(QString unsupportedText MEMBER unsupportedText)
    Q_PROPERTY(bool isReading MEMBER isReading)
    Q_PROPERTY(QString notFound MEMBER notFound)

public:
    QString title{};
    bool isSupported = true;
    QString unsupportedText{};
    bool isReading = false;
    QString notFound{}; // for `Text.StyledText`, empty while there is something to show

    bool operator==(const SplitTunnelingPage &) const = default;
};
SplitTunnelingPage splitTunnelingPage(const SplitTunnelingState &state, const Catalog &catalog);
// The apps with the search in their name.
QList<AppRow> appRows(const SplitTunnelingState &state);

// What the page says in a dialog.
enum class AppNotice {
    None,
    MayRunAlready,
    CanNotBeExcluded,
    NotSupported,
    NotStarted, // the app or krtek-exclude
    NoCommand   // there is nothing to start in the desktop file
};

struct AppDialog {
    Q_GADGET
    Q_PROPERTY(QString text MEMBER text)
    Q_PROPERTY(QString closeText MEMBER closeText)
    Q_PROPERTY(QString iconName MEMBER iconName)
    Q_PROPERTY(bool isProblem MEMBER isProblem)
    Q_PROPERTY(bool offersStart MEMBER offersStart)
    Q_PROPERTY(bool isInformation MEMBER isInformation)

public:
    QString text{};
    QString closeText{};
    QString iconName{};
    bool isProblem = false; // the icon is pink
    bool offersStart = false;
    bool isInformation = false;

    bool operator==(const AppDialog &) const = default;
};

// What comes before an app starts, if anything.
AppNotice noticeBefore(const App &app, bool isSupported);
// `name`: of the app that it is about.
AppDialog appDialog(AppNotice notice, const QString &name, const Catalog &catalog);

} // namespace krtek::desktop

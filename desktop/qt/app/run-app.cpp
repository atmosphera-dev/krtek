// SPDX-License-Identifier: GPL-3.0-or-later
#include "run-app.h"

#include "app-info.h"
#include "app-life.h"
#include "catalog.h"
#include "end-signals.h"
#include "fonts.h"
#include "keep-language.h"
#include "logs.h"
#include "old-caches.h"
#include "preferences.h"
#include "single-instance.h"

#include <QGuiApplication>
#include <QIcon>
#include <QLoggingCategory>
#include <QScopeGuard>

using namespace Qt::StringLiterals;

namespace krtek::app {

namespace {

Q_LOGGING_CATEGORY(log, "krtek.start")

SessionOptions optionsFor(const CommandLine &commandLine) {
    SessionOptions options;
    if (commandLine.ignoreSocketUidCheck)
        options.client.owner.reset();
    return options;
}

} // namespace

int runApp(int &argc, char **argv, const CommandLine &commandLine) {
    // The desktop asks for the name while the application object is made.
    QGuiApplication::setDesktopFileName(QString::fromLatin1(appId));
    QCoreApplication::setApplicationName(productName());
    const QGuiApplication application(argc, argv);
    // Until the window has its own, see WindowIcon. A Wayland desktop that doesn't take that finds this one by the name.
    QGuiApplication::setWindowIcon(QIcon::fromTheme(QString::fromLatin1(appId)));
    const EndSignals endSignals;
    QObject::connect(&endSignals, &EndSignals::received, qApp, &QCoreApplication::quit);
    // Before anything is read or written that belongs to the one that runs.
    const QString activationToken = takeActivationToken();
    SingleInstance instance(QDBusConnection::sessionBus());
    if (const auto role = instance.begin(activationToken); role != SingleInstance::Role::First)
        return role == SingleInstance::Role::Second ? 0 : 1;
    const Logs logs(preferencesFolder() + u"/logs"_s);
    qCInfo(log).noquote() << "Running version" << productVersion();
    const auto end = qScopeGuard([] { qCInfo(log) << "The app has ended"; });
    if (const auto removed = removeOldCaches(preferencesFolder()); !removed.isEmpty())
        qCInfo(log).noquote() << "Removed from the Electron app:" << removed.join(u", "_s);
    ui::installFonts();

    Preferences preferences;
    Catalog catalog;
    keepChosenLanguage(catalog, preferences);

    Session session(catalog, preferences, optionsFor(commandLine));
    MainWindow mainWindow(session);
    auto *window = mainWindow.window();
    if (!window)
        return 1;
    AppLife life(session, mainWindow);
    QObject::connect(&instance, &SingleInstance::activated, &life, &AppLife::showWindow);
    if (commandLine.quitAfterLoad)
        QObject::connect(window, &QQuickWindow::frameSwapped, qApp, &QCoreApplication::quit,
                         Qt::QueuedConnection);
    life.start(activationToken);
    return QGuiApplication::exec();
}

} // namespace krtek::app

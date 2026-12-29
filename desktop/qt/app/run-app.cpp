// SPDX-License-Identifier: GPL-3.0-or-later
#include "run-app.h"

#include "app-info.h"
#include "catalog.h"
#include "fonts.h"
#include "main-window.h"
#include "notifier.h"
#include "preferences.h"
#include "reduced-motion.h"
#include "tray.h"
#include "window-controller.h"

#include <QGuiApplication>

using namespace Qt::StringLiterals;

namespace krtek::app {

namespace {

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
    ui::installFonts();

    Preferences preferences;
    Catalog catalog;
    const auto chooseLanguage = [&] { catalog.setLanguage(preferences.values().preferredLocale); };
    chooseLanguage();
    QObject::connect(&preferences, &Preferences::changed, &catalog, chooseLanguage);

    Session session(catalog, preferences, optionsFor(commandLine));
    MainWindow mainWindow(session);
    auto *window = mainWindow.window();
    if (!window)
        return 1;
    const ReducedMotion reducedMotion(QDBusConnection::sessionBus());
    QObject::connect(&reducedMotion, &ReducedMotion::changed, window,
                     [&] { mainWindow.setReducedMotion(reducedMotion.isReduced()); });
    WindowStateStore windowState;
    WindowController controller(*window, windowState, placementOn(QGuiApplication::platformName()));
    Tray tray(catalog, preferences, session.service, session.account, session.home,
              session.connection, QDBusConnection::sessionBus());
    QObject::connect(&reducedMotion, &ReducedMotion::changed, &tray,
                     [&] { tray.setReducedMotion(reducedMotion.isReduced()); });
    QObject::connect(&tray, &Tray::clicked, &controller, &WindowController::toggle);
    QObject::connect(&tray, &Tray::openRequested, &controller, [&] { controller.show(); });
    // The app also ends if that failed.
    QObject::connect(&tray, &Tray::quitRequested, qApp, [&] {
        session.connection.disconnectTunnel(tunnel::DisconnectSource::TrayDisconnectQuit)
            .then(qApp, &QCoreApplication::quit);
    });
    Notifier notifier(catalog, preferences, session.service, session.account, session.connection,
                      session.versions, session.links, QDBusConnection::sessionBus(),
                      [&controller] { return controller.isVisible(); });
    QObject::connect(&notifier, &Notifier::dotChanged, &tray, &Tray::setDot);
    QObject::connect(&notifier, &Notifier::openRequested, &controller, &WindowController::show);
    QObject::connect(window, &QWindow::activeChanged, &notifier, [&] {
        if (window->isActive())
            notifier.onWindowActive();
    });
    if (commandLine.quitAfterLoad)
        QObject::connect(window, &QQuickWindow::frameSwapped, qApp, &QCoreApplication::quit,
                         Qt::QueuedConnection);
    controller.show();
    return QGuiApplication::exec();
}

} // namespace krtek::app

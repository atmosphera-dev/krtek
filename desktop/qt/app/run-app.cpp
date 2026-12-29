// SPDX-License-Identifier: GPL-3.0-or-later
#include "run-app.h"

#include "app-info.h"
#include "catalog.h"
#include "fonts.h"
#include "main-window.h"
#include "preferences.h"
#include "reduced-motion.h"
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
    QCoreApplication::setApplicationName(u"Krtek"_s);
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
    if (commandLine.quitAfterLoad)
        QObject::connect(window, &QQuickWindow::frameSwapped, qApp, &QCoreApplication::quit,
                         Qt::QueuedConnection);
    controller.show();
    return QGuiApplication::exec();
}

} // namespace krtek::app

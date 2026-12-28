// SPDX-License-Identifier: GPL-3.0-or-later
#include "run-app.h"

#include "app-info.h"
#include "catalog.h"
#include "fonts.h"
#include "preferences.h"
#include "reduced-motion.h"
#include "tr.h"
#include "window-controller.h"

#include <QGuiApplication>
#include <QQmlApplicationEngine>
#include <QQuickWindow>

using namespace Qt::StringLiterals;

namespace krtek::app {

QQuickWindow *openWindow(QQmlApplicationEngine &engine) {
    engine.loadFromModule("Krtek.App", "Main");
    return qobject_cast<QQuickWindow *>(engine.rootObjects().value(0));
}

int runApp(int &argc, char **argv, const CommandLine &commandLine) {
    // The desktop asks for the name while the application object is made.
    QGuiApplication::setDesktopFileName(QString::fromLatin1(appId));
    QCoreApplication::setApplicationName(u"Krtek"_s);
    const QGuiApplication application(argc, argv);
    ui::installFonts();

    const Preferences preferences;
    Catalog catalog;
    const auto chooseLanguage = [&] { catalog.setLanguage(preferences.values().preferredLocale); };
    chooseLanguage();
    QObject::connect(&preferences, &Preferences::changed, &catalog, chooseLanguage);

    QQmlApplicationEngine engine;
    engine.singletonInstance<ui::Tr *>("Krtek.Ui", "Tr")->setCatalog(&catalog);
    const ReducedMotion reducedMotion(QDBusConnection::sessionBus());
    auto *theme = engine.singletonInstance<QObject *>("Krtek.Ui", "Theme");
    QObject::connect(&reducedMotion, &ReducedMotion::changed, theme, [&, theme] {
        theme->setProperty("reducedMotion", reducedMotion.isReduced());
    });
    auto *window = openWindow(engine);
    if (!window)
        return 1;
    WindowStateStore windowState;
    WindowController controller(*window, windowState, placementOn(QGuiApplication::platformName()));
    if (commandLine.quitAfterLoad)
        QObject::connect(window, &QQuickWindow::frameSwapped, qApp, &QCoreApplication::quit,
                         Qt::QueuedConnection);
    controller.show();
    return QGuiApplication::exec();
}

} // namespace krtek::app

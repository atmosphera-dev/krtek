// SPDX-License-Identifier: GPL-3.0-or-later
#include "run-app.h"

#include "app-info.h"
#include "preferences.h"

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

    const Preferences preferences;

    QQmlApplicationEngine engine;
    auto *window = openWindow(engine);
    if (!window)
        return 1;
    if (commandLine.quitAfterLoad)
        QObject::connect(window, &QQuickWindow::frameSwapped, qApp, &QCoreApplication::quit,
                         Qt::QueuedConnection);
    window->show();
    return QGuiApplication::exec();
}

} // namespace krtek::app

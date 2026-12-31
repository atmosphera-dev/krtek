// SPDX-License-Identifier: GPL-3.0-or-later
#include "main-window.h"

#include "tr.h"

using namespace Qt::StringLiterals;

namespace krtek::app {

MainWindow::MainWindow(Session &session) : m_frame(session), m_pages(session) {
    m_engine.singletonInstance<ui::Tr *>("Krtek.Ui", "Tr")->setCatalog(&session.catalog);
    m_engine.setInitialProperties(
        {{u"frame"_s, QVariant::fromValue(&m_frame)}, {u"pages"_s, QVariant::fromValue(&m_pages)}});
    m_engine.loadFromModule("Krtek.App", "Main");
    m_window = qobject_cast<QQuickWindow *>(m_engine.rootObjects().value(0));
    if (m_window)
        follow(session);
}

void MainWindow::setReducedMotion(bool isReduced) {
    m_engine.singletonInstance<QObject *>("Krtek.Ui", "Theme")
        ->setProperty("reducedMotion", isReduced);
}

void MainWindow::follow(Session &session) {
    session.parentWindow.setWindow(m_window);
    m_icon = std::make_unique<WindowIcon>(*m_window, session.home);
    QObject::connect(m_window, &QWindow::visibleChanged, &session.navigation,
                     [&session](bool visible) { session.navigation.setWindowHidden(!visible); });
    QObject::connect(m_window, &QWindow::activeChanged, &session.navigation, [this, &session] {
        if (m_window->isActive())
            session.onWindowActive();
    });
}

} // namespace krtek::app

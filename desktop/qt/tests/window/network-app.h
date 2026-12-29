// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "app-for-tests.h"

#include <QJsonObject>

// Something for the fake service with other values in it. Null takes one away.
QJsonObject changed(QJsonObject object, const QJsonObject &changes);

// The window on the pages of private networks and tools. They are longer than the window, so what a test
// clicks is scrolled to first.
class NetworkApp : public AppForTests {
public:
    // Opens once the app has found out what the service can do. It asks for that with the same calls that a
    // test holds back or counts.
    explicit NetworkApp(const Options &options);
    explicit NetworkApp(const QString &scene = QStringLiteral("logged-in"));

    // From the main page or the gear to the page behind these names.
    void open(const QStringList &names);
    // A page that is reached from the settings.
    void open(krtek::Route page);
    // The control with this name on the page. The one with this number, if there are several.
    QQuickItem *onPage(const QString &name, int number = 1);
    void push(const QString &name, int number = 1);
    // Takes the place of what is in a field.
    void enter(const QString &field, const QString &text, int number = 1);
    QString valueOf(const QString &field, int number = 1);
    // Which of two switches or choices is on.
    bool isOn(const QString &name);

    void scroll(qreal contentY);
    qreal scrolled();
    // How much of the page is empty below its last text or control.
    qreal emptyEnd();
    // Until this text is in the middle.
    void scrollToText(const QString &text);
    // By most of what is seen of the page. False at its end.
    bool scrollOn();

    // What can be chosen in the menu that is open.
    QList<QQuickItem *> options();
    void choose(const QString &option);

    // The dialog that is open, as one text. Empty without one.
    QString dialogText();
    void answer(const QString &button);
    // Something on the page without a name for screen readers, also if it isn't shown.
    QQuickItem *part(const QString &objectName);
    // Everything that is written on the page.
    QString pageText();
    // The line above the buttons of an editor.
    QString errorText();

    // Goes to a control with Tab, as somebody without a mouse. False if Tab never gets there.
    bool tabTo(const QString &name);

    // Merges something into the settings of private networks, as another app does, and waits for it.
    void changePolicy(const QJsonObject &change);
    const krtek::networks::Policy &policy() const { return *session.policySaver.policy(); }
    // The next event of the service, with a revision that is newer than those of the scene.
    void sendStatus(const QString &kind, QJsonObject status);

    // Where everything in the window is that can be clicked or typed in, in the order of the page.
    QList<QRectF> positions();
    // Texts and controls that stick out of the window or of their page.
    QStringList stickingOut();
    // The objects of the window that have a property with this text. Fields are among them.
    QStringList objectsWith(const QString &text);

private:
    QQuickItem *page();
    QQuickItem *dialog();
    QQuickItem *scrollArea();
    void scrollTo(QQuickItem *item);
    int m_revision = 1000;
};

inline const QList<QSize> bothSizes{{800, 640}, {640, 480}};

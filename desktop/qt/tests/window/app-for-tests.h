// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "client-for-tests.h"
#include "fake-service.h"
#include "main-window.h"

#include <QAccessible>
#include <QQuickItem>
#include <QTest>

// Lets this program look for its settings in a temporary folder.
struct FoldersForTests {
    FoldersForTests();
};

// The window of the app, connected to a fake service. Controls are found as a screen reader finds them:
// by their name. So every control that a test uses has one.
class AppForTests {
public:
    // What a test wants to be different, before the window opens.
    struct Options {
        QString scene = QStringLiteral("logged-in");
        bool startService = true;
        // What the service has to know before the app asks it.
        std::function<void(FakeService &)> prepareService{};
        // Otherwise the test opens the window, or something does that it looks at.
        bool showWindow = true;
        // The user has seen the changes in this version, so there is no notice about them.
        bool changesSeen = true;
        QStringList serviceCommand{QStringLiteral("echo"), QStringLiteral("ActiveState=active")};
        // Then a service that has stopped answering is noticed soon.
        bool isImpatient = false;
        krtek::app::Account::Clock clock = &QDateTime::currentDateTimeUtc;
        // The clocks of the app and the service stand still at this moment.
        QDateTime now{};
        std::chrono::milliseconds resetDelay = std::chrono::minutes(2);
        std::chrono::milliseconds loginResultTime{0};
        std::chrono::milliseconds importResultTime = std::chrono::minutes(2);
        std::chrono::milliseconds apiResultTime = std::chrono::minutes(2);
        std::chrono::milliseconds apiReachableTime{0};
        std::function<void(krtek::PreferenceValues &)> preferences{};
        QString pingProgram = QStringLiteral("false");
        // From the start, and not chosen later.
        QString language{};
        QString version = krtek::productVersion();
        QString changes = krtek::app::Versions::writtenChanges();
        // An app has started when krtek-exclude ends without an error, however long that takes.
        krtek::app::Apps::Options apps{.startTime = std::chrono::hours(1)};
    };
    explicit AppForTests(const Options &options);
    explicit AppForTests(const QString &scene = QStringLiteral("logged-in"));
    ~AppForTests();

    // Has to come before anything that looks for its settings.
    const FoldersForTests folders;
    FakeService service;
    krtek::Preferences preferences;
    krtek::Catalog catalog;
    QList<QUrl> openedLinks;
    // How often the app wanted to end.
    int timesEnded = 0;
    const struct Prepared {
        Prepared(const Options &options, FakeService &service, krtek::Preferences &preferences,
                 krtek::Catalog &catalog);
    } prepared;
    krtek::app::Session session;
    krtek::app::MainWindow mainWindow;
    QQuickWindow &window;

    // Lets a call go on that was held back, once the service has got it.
    void release(const QString &call);
    // What the service gets with this call, once it has got it.
    QString waitForRequest(const QString &call);

    // Returns when everything that belongs to the scene has arrived.
    void showScene(const QString &name);
    void resize(const QSize &size);
    krtek::Route route() const { return session.navigation.shown().route; }

    // The shown control with this name. Without one the test ends with a list of what is there.
    QQuickItem *control(const QString &name, QAccessible::Role role = QAccessible::NoRole);
    bool has(const QString &name, QAccessible::Role role = QAccessible::NoRole);
    // Until something with this name is shown.
    void waitFor(const QString &name);
    bool isEnabled(const QString &name);
    // A switch or a checkbox, as a screen reader hears it.
    bool isChecked(const QString &name);
    // What is said about it besides its name, for example the state of a connection.
    QString description(const QString &name, QAccessible::Role role = QAccessible::NoRole);
    // An item without a name for screen readers.
    QQuickItem *item(const QString &objectName);
    // The shown items of a QML type, in the order of the tree.
    QList<QQuickItem *> items(const QString &type);

    void click(const QString &name, QAccessible::Role role = QAccessible::NoRole);
    void click(QQuickItem *item);
    // Into what has the focus.
    void type(const QString &text);
    // Clicks a field and types into it.
    void fill(const QString &field, const QString &text);
    void press(Qt::Key key, Qt::KeyboardModifiers modifiers = Qt::NoModifier);
    // The name of what has the focus.
    QString focusName() const;

    // Everything that was read to screen readers since the last question.
    QStringList takeAnnouncements();

private:
    QList<QAccessibleInterface *> everything();
    QAccessibleInterface *find(const QString &name, QAccessible::Role role);
};

// SPDX-License-Identifier: GPL-3.0-or-later
#include "app-for-tests.h"

#include "app-info.h"
#include "fonts.h"
#include "keep-language.h"

#include <QTemporaryDir>

#include <algorithm>

using namespace Qt::StringLiterals;
using namespace krtek;

namespace {

constexpr int patience = 20'000;
QStringList announcements;

void listen(QAccessibleEvent *event) {
    if (event->type() == QAccessible::Announcement)
        announcements << static_cast<QAccessibleAnnouncementEvent *>(event)->message();
}

service::ClientOptions clientOptions(const FakeService &service, bool isImpatient) {
    using namespace std::chrono_literals;
    auto options = optionsFor(service);
    if (isImpatient) {
        options.answerWithin = 2s;
        options.hangsAfter = 2s;
        options.askEvery = 100ms;
    }
    return options;
}

app::SessionOptions sessionOptions(const FakeService &service, const AppForTests::Options &options,
                                   QList<QUrl> &openedLinks, int &timesEnded) {
    return {.client = clientOptions(service, options.isImpatient),
            .serviceCommand = options.serviceCommand,
            .openLink = [&openedLinks](const QUrl &url) { openedLinks << url; },
            .endApp = [&timesEnded] { ++timesEnded; },
            .pingProgram = options.pingProgram,
            .apps = options.apps,
            .clock = options.now.isValid() ? [now = options.now] { return now; } : options.clock,
            .resetDelay = options.resetDelay,
            .loginResultTime = options.loginResultTime,
            .leastVoucherTime = std::chrono::milliseconds(0),
            .importResultTime = options.importResultTime,
            .leastApiTestTime = std::chrono::milliseconds(0),
            .apiResultTime = options.apiResultTime,
            .apiReachableTime = options.apiReachableTime,
            .version = options.version,
            .changes = options.changes,
            .isDevelopment = false};
}

void collect(QAccessibleInterface *from, QList<QAccessibleInterface *> &found) {
    for (int i = 0; i < from->childCount(); ++i) {
        auto *child = from->child(i);
        if (!child || child->state().invisible)
            continue;
        found << child;
        collect(child, found);
    }
}

void collectItems(QQuickItem *from, QList<QQuickItem *> &found) {
    for (auto *child : from->childItems()) {
        if (child->isVisible()) {
            found << child;
            collectItems(child, found);
        }
    }
}

} // namespace

AppForTests::AppForTests(const QString &scene) : AppForTests(Options{.scene = scene}) {}

// Not the settings of whoever starts a test or takes pictures without test-env.
FoldersForTests::FoldersForTests() {
    static const QTemporaryDir folder;
    if (!folder.isValid())
        qFatal("There is no place for the settings of a test");
    for (const char *name :
         {"XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_STATE_HOME", "XDG_CACHE_HOME"})
        qputenv(name, QFile::encodeName(folder.filePath(QString::fromLatin1(name))));
}

// Everything that has to be there before the session starts.
AppForTests::Prepared::Prepared(const Options &options, FakeService &service,
                                Preferences &preferences, Catalog &catalog) {
    ui::installFonts();
    QAccessible::setActive(true);
    if (options.startService)
        service.start(options.scene, options.now);
    if (options.prepareService)
        options.prepareService(service);
    // Tests in the same program have the same file.
    preferences.change([&](auto &values) {
        values = {};
        if (!options.language.isEmpty())
            values.preferredLocale = options.language;
        if (options.changesSeen)
            values.changelogDisplayedForVersion = versions::shownVersion(options.version);
        if (options.preferences)
            options.preferences(values);
    });
    app::keepChosenLanguage(catalog, preferences);
}

AppForTests::AppForTests(const Options &options)
    : prepared(options, service, preferences, catalog),
      session(catalog, preferences, sessionOptions(service, options, openedLinks, timesEnded)),
      mainWindow(session), window(*mainWindow.window()) {
    QAccessible::installUpdateHandler(listen);
    announcements.clear();
    mainWindow.setReducedMotion(true);
    if (!options.showWindow)
        return;
    window.show();
    window.requestActivate();
    if (!QTest::qWaitForWindowActive(&window, patience))
        qFatal("The window does not open");
    if (options.startService &&
        !QTest::qWaitFor([this] { return route() == Route::Main && items(u"Page"_s).size() == 1; },
                         patience))
        qFatal("The app does not connect");
}

AppForTests::~AppForTests() {
    QAccessible::installUpdateHandler(nullptr);
}

void AppForTests::release(const QString &call) {
    waitForCall(service, call);
    service.release(call);
}

QString AppForTests::waitForRequest(const QString &call) {
    QJsonValue request = QJsonValue::Undefined;
    if (!QTest::qWaitFor([&] { return !(request = service.takeRequest(call)).isUndefined(); },
                         patience))
        qFatal("The service never got %ls", qUtf16Printable(call));
    return request.toString();
}

void AppForTests::showScene(const QString &name) {
    const auto last = service.showScene(name);
    const auto hasArrived = [this, last] {
        const auto &local = session.service.networks().local;
        return local && local->revision >= last;
    };
    if (!QTest::qWaitFor(hasArrived, patience))
        qFatal("The scene %ls does not arrive", qUtf16Printable(name));
    // Mullvad's answer about the time is on its way.
    if (session.account.isLoggedIn()) {
        session.account.readTimeAgain();
        ::waitFor(session.client.getExpiry(session.account.number()));
    }
    QTest::qWait(0);
    // Layouts are done before the next frame.
    window.grabWindow();
}

void AppForTests::resize(const QSize &size) {
    window.resize(size);
    if (!QTest::qWaitFor([&] { return window.contentItem()->size() == QSizeF(size); }, patience))
        qFatal("The window does not get its size");
    // Layouts are done before the next frame.
    window.grabWindow();
}

QList<QAccessibleInterface *> AppForTests::everything() {
    window.grabWindow();
    QList<QAccessibleInterface *> found;
    collect(QAccessible::queryAccessibleInterface(&window), found);
    return found;
}

QAccessibleInterface *AppForTests::find(const QString &name, QAccessible::Role role) {
    for (auto *control : everything()) {
        // Qt has no name for a field that hides what is typed, so there it is in the description.
        const auto kind =
            control->state().passwordEdit ? QAccessible::Description : QAccessible::Name;
        // A group can have the name of what is in it.
        if (control->text(kind) == name &&
            (role == QAccessible::NoRole ? control->role() != QAccessible::Grouping
                                         : control->role() == role))
            return control;
    }
    return nullptr;
}

QQuickItem *AppForTests::control(const QString &name, QAccessible::Role role) {
    if (auto *found = find(name, role))
        return qobject_cast<QQuickItem *>(found->object());
    QStringList names;
    for (auto *control : everything())
        names << control->text(QAccessible::Name);
    qFatal("Nothing is called \"%ls\". There is: %ls", qUtf16Printable(name),
           qUtf16Printable(names.join(u" | ")));
}

bool AppForTests::has(const QString &name, QAccessible::Role role) {
    return find(name, role) != nullptr;
}

void AppForTests::waitFor(const QString &name) {
    if (!QTest::qWaitFor([&] { return has(name); }, patience))
        control(name);
}

bool AppForTests::isEnabled(const QString &name) {
    return control(name)->isEnabled();
}

bool AppForTests::isChecked(const QString &name) {
    const auto state =
        QAccessible::queryAccessibleInterface(control(name, QAccessible::CheckBox))->state();
    if (!state.checkable)
        qFatal("%ls is neither on nor off", qUtf16Printable(name));
    return state.checked;
}

QString AppForTests::description(const QString &name, QAccessible::Role role) {
    auto *interface = QAccessible::queryAccessibleInterface(control(name, role));
    return interface->text(QAccessible::Description);
}

QQuickItem *AppForTests::item(const QString &objectName) {
    if (auto *found = window.findChild<QQuickItem *>(objectName))
        return found;
    qFatal("There is no item %ls", qUtf16Printable(objectName));
}

QList<QQuickItem *> AppForTests::items(const QString &type) {
    QList<QQuickItem *> found;
    collectItems(window.contentItem(), found);
    found.removeIf([&](const QQuickItem *item) {
        // Types that build on it have it as a super class.
        for (const auto *meta = item->metaObject(); meta; meta = meta->superClass()) {
            const auto name = QString::fromLatin1(meta->className());
            if (name == type || name.startsWith(type + "_QML"_L1))
                return false;
        }
        return true;
    });
    return found;
}

void AppForTests::click(const QString &name, QAccessible::Role role) {
    click(control(name, role));
}

void AppForTests::click(QQuickItem *item) {
    const QPointF middle(item->width() / 2, item->height() / 2);
    // As a mouse does it. Without the way there an item would never hear that the mouse has left. Qt hears no
    // move to where the mouse has been before, which can be in the window of an earlier test.
    const QPoint place = item->mapToScene(middle).toPoint();
    QTest::mouseMove(&window, place - QPoint(1, 1));
    QTest::mouseMove(&window, place);
    QTest::mouseClick(&window, Qt::LeftButton, {}, place);
}

void AppForTests::type(const QString &text) {
    for (const QChar character : text)
        QTest::keyClick(&window, character.toLatin1());
}

void AppForTests::fill(const QString &field, const QString &text) {
    click(field, QAccessible::EditableText);
    type(text);
}

void AppForTests::press(Qt::Key key, Qt::KeyboardModifiers modifiers) {
    QTest::keyClick(&window, key, modifiers);
}

QString AppForTests::focusName() const {
    auto *item = window.activeFocusItem();
    auto *interface = item ? QAccessible::queryAccessibleInterface(item) : nullptr;
    return interface ? interface->text(QAccessible::Name) : QString();
}

QStringList AppForTests::takeAnnouncements() {
    return std::exchange(announcements, {});
}

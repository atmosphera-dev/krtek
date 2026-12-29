// SPDX-License-Identifier: GPL-3.0-or-later
#include "desktop-pictures.h"

using namespace Qt::StringLiterals;
using namespace krtek;

namespace {

using App = AppForTests;

const QString messageField = u"What happened?"_s;

void open(App &app, Route route) {
    app.session.navigation.push(route);
    QTRY_VERIFY(app.route() == route && app.items(u"Page"_s).size() == 1);
}

void press(App &app, const QString &name) {
    app.waitFor(name);
    app.click(name, QAccessible::Button);
    QTest::qWait(300);
}

void openApps(App &app) {
    open(app, Route::SplitTunneling);
    app.waitFor(u"Files"_s);
    // Their icons are read in the background.
    QTest::qWait(300);
}

std::function<void(App &)> pressApp(const QString &name) {
    return [name](App &app) {
        openApps(app);
        press(app, name);
    };
}

std::function<void(App &)> searchFor(const QString &text) {
    return [text](App &app) {
        openApps(app);
        app.fill(u"Search for..."_s, text);
        QTest::qWait(300);
    };
}

void openUnsupported(App &app) {
    app.service.control(u"answer"_s, {{u"call"_s, u"SplitTunnelIsSupported"_s},
                                      {u"type"_s, u"BoolValue"_s},
                                      {u"value"_s, false},
                                      {u"times"_s, 99}});
    app.service.control(u"end_streams"_s);
    QTRY_COMPARE(app.route(), Route::Launch);
    QTRY_COMPARE_WITH_TIMEOUT(app.route(), Route::Main, 20'000);
    openApps(app);
}

// Scrolled on to the end, as the second part of a page.
void scrollToEnd(App &app) {
    auto *area = app.items(u"ScrollArea"_s).first();
    area->setProperty("contentY", area->property("contentHeight").toReal() - area->height());
}

// The Electron app has scrolled there in the small window, to show the app that was clicked.
void showLastApp(App &app) {
    if (app.window.width() < 700)
        app.items(u"ScrollArea"_s).first()->setProperty("contentY", 145);
}

void openReport(App &app) {
    open(app, Route::ProblemReport);
}

std::function<void(App &)> review(const QString &message, const QString &pressed = {}) {
    return [message, pressed](App &app) {
        app.session.problemReport.message = message;
        openReport(app);
        press(app, u"Review issue"_s);
        if (!pressed.isEmpty())
            press(app, pressed);
    };
}

} // namespace

QList<PagePicture> desktopPictures(const AppsForTests &apps) {
    apps.addApp("Files", "files", "#4a90d9");
    apps.addApp("Firefox", "firefox", "#e66000");
    apps.addApp(
        "An application with a name that is much longer than the names of other applications",
        "long", "#6ec244");
    apps.addApp("Missing", "missing", "#a59b8f");
    apps.addApp("Music", "music");
    apps.addApp("Terminal", "gnome-terminal", "#544c40");
    const QString message = u"The mole does not wave any more."_s;
    return {
        {u"S44_apps"_s, u"logged-in"_s, openApps},
        {u"S44_apps-part2"_s, u"logged-in"_s, openApps, scrollToEnd},
        {u"S44_search"_s, u"logged-in"_s, searchFor(u"fi"_s)},
        {u"S44_search-nothing"_s, u"logged-in"_s, searchFor(u"nowhere"_s)},
        {u"S44_warning"_s, u"logged-in"_s, pressApp(u"Firefox"_s)},
        {u"S44_problematic"_s, u"logged-in"_s, pressApp(u"Terminal"_s), showLastApp},
        {u"S44_launch-failed"_s, u"logged-in"_s, pressApp(u"Missing"_s)},
        {u"S44_not-supported"_s, u"logged-in"_s, openUnsupported},
        {u"S44_not-supported-info"_s, u"logged-in"_s,
         [](App &app) {
             openUnsupported(app);
             press(app, u"Click here to learn more"_s);
         }},
        {u"S44_loading"_s, u"logged-in"_s,
         [&apps](App &app) {
             // The question for the theme takes longer than the pictures.
             apps.addProgram(u"gsettings"_s, "exec sleep 4\n");
             open(app, Route::SplitTunneling);
         }},
        {u"S49_latest-version"_s, u"logged-in"_s, [](App &app) { open(app, Route::AppUpgrade); }},
        {u"S49_update"_s, u"upgrade-available"_s, [](App &app) { open(app, Route::AppUpgrade); }},
        {u"S50_empty"_s, u"logged-in"_s, openReport},
        {u"S50_filled"_s, u"logged-in"_s,
         [message](App &app) {
             openReport(app);
             app.fill(messageField, message);
         }},
        {u"S50_collecting"_s, u"logged-in"_s,
         [&apps](App &app) {
             apps.addProgram(u"krtek-problem-report"_s, "exec sleep 20\n");
             openReport(app);
             press(app, u"View app logs"_s);
         }},
        {u"S50_logs-failed"_s, u"logged-in"_s,
         [&apps](App &app) {
             apps.addProgram(u"krtek-problem-report"_s, "exit 1\n");
             openReport(app);
             press(app, u"View app logs"_s);
         }},
        {u"S50_review"_s, u"logged-in"_s, review(message)},
        {u"S50_review-copied"_s, u"logged-in"_s, review(message, u"Copy issue text"_s)},
        {u"S50_review-too-long"_s, u"logged-in"_s,
         review(u"The mole does not wave. "_s.repeated(200))},
        {u"S50_old-version"_s, u"upgrade-available"_s,
         [](App &app) {
             app.waitFor(u"UPDATE AVAILABLE"_s);
             openReport(app);
         }},
    };
}

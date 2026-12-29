// SPDX-License-Identifier: GPL-3.0-or-later
#include "settings-pictures.h"

using namespace Qt::StringLiterals;
using namespace krtek;

namespace {

using App = AppForTests;

// Also what is below the part that is shown.
void press(App &app, const QString &name, QAccessible::Role role = QAccessible::NoRole) {
    app.waitFor(name);
    app.control(name, role)->forceActiveFocus(Qt::TabFocusReason);
    app.press(Qt::Key_Space);
    QTest::qWait(100);
}

void openSettings(App &app) {
    app.click(u"Settings"_s, QAccessible::Button);
    app.waitFor(u"User interface settings"_s);
}

// Scrolls on to a part as in the pictures of the Electron app: each time by 85 % of what is shown.
void scrollTo(App &app, int part) {
    auto *area = app.items(u"ScrollArea"_s).last();
    const qreal end = area->property("contentHeight").toReal() - area->height();
    area->setProperty("contentY", qMin(end, (part - 1) * 0.85 * area->height()));
}

void scrollToEnd(App &app) {
    scrollTo(app, 100);
}

void openAutoConnect(App &app) {
    openSettings(app);
    press(app, u"Auto-connect & Lockdown mode"_s);
    app.waitFor(u"Lockdown mode"_s);
}

} // namespace

const QList<PagePicture> &settingsPictures() {
    static const QList<PagePicture> all{
        {u"S28_logged-in"_s, u"logged-in"_s, openSettings},
        {u"S28_logged-out"_s, u"first-start"_s, openSettings},
        {u"S28_connected"_s, u"connected-with-features"_s, openSettings},
        {u"S28_needs-attention"_s, u"split-dns-needs-attention"_s, openSettings},
        {u"S28_update"_s, u"upgrade-available"_s, openSettings},
        {u"S28_with-tunnel"_s, u"split-dns"_s, openSettings},
        {u"S28_quitting"_s, u"tunnel-connected"_s,
         [](App &app) {
             openSettings(app);
             app.service.holdNext(u"SetLocalNetworkAccess"_s, 5);
             press(app, u"Disconnect & quit"_s);
         },
         scrollToEnd},
        {u"S28_quit-failed"_s, u"tunnel-connected"_s,
         [](App &app) {
             openSettings(app);
             app.service.control(u"fail"_s, {{u"call"_s, u"SetLocalNetworkAccess"_s},
                                             {u"code"_s, u"INTERNAL"_s},
                                             {u"times"_s, 9}});
             press(app, u"Disconnect & quit"_s);
             app.waitFor(u"Could not save the rules. Try again."_s);
         },
         scrollToEnd},
        {u"S29_off"_s, u"logged-in"_s, openAutoConnect},
        {u"S29_logged-out"_s, u"first-start"_s, openAutoConnect},
        {u"S29_on"_s, u"locked-down"_s,
         [](App &app) {
             openAutoConnect(app);
             app.click(u"Auto-connect"_s, QAccessible::CheckBox);
         }},
        {u"S29_info"_s, u"logged-in"_s,
         [](App &app) {
             openAutoConnect(app);
             app.click(u"More information"_s);
         }},
        {u"S29_question-lockdown"_s, u"logged-in"_s,
         [](App &app) {
             openAutoConnect(app);
             app.click(u"Lockdown mode"_s, QAccessible::CheckBox);
         }},
    };
    return all;
}

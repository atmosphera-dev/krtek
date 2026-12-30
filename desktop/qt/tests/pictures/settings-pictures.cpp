// SPDX-License-Identifier: GPL-3.0-or-later
#include "settings-pictures.h"

#include "shared-portal.h"

#include <QTemporaryDir>

using namespace Qt::StringLiterals;
using namespace krtek;

namespace {

using App = AppForTests;

const auto blockers = u"DNS content blockers"_s;
const auto customDns = u"Use custom DNS server"_s;
const auto noAddresses = u"{ \"relay_overrides\": [] }"_s;

// With the mouse, as in the pictures of the Electron app: what the keyboard presses has a frame.
void scrollAndClick(App &app, QQuickItem *item) {
    for (auto *area : app.items(u"ScrollArea"_s)) {
        if (area->isAncestorOf(item))
            QMetaObject::invokeMethod(area, "show", item);
    }
    app.window.grabWindow();
    app.click(item);
}

// Also what is below the part that is shown.
void press(App &app, const QString &name, QAccessible::Role role = QAccessible::NoRole) {
    app.waitFor(name);
    scrollAndClick(app, app.control(name, role));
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

void openVpnSettings(App &app) {
    openSettings(app);
    press(app, u"Mullvad settings"_s);
    app.waitFor(u"Use custom DNS server"_s);
}

// The same, and then something is pressed.
std::function<void(App &)> vpnSettings(const QStringList &pressed, const QString &typed = {}) {
    return [pressed, typed](App &app) {
        openVpnSettings(app);
        for (const auto &name : pressed) {
            app.waitFor(name);
            app.click(name);
            QTest::qWait(400);
        }
        if (typed.isEmpty())
            return;
        app.type(typed);
        app.press(Qt::Key_Return);
        QTest::qWait(400);
    };
}

void openOverrides(App &app) {
    openVpnSettings(app);
    press(app, u"Server IP override"_s);
    app.waitFor(u"Import file"_s);
}

// Types a text to import, and saves it.
std::function<void(App &)> importText(const QString &text, bool saves) {
    return [text, saves](App &app) {
        openOverrides(app);
        app.click(u"Import via text"_s);
        app.waitFor(u"Save"_s);
        QTest::qWait(300);
        if (!text.isEmpty())
            app.fill(u"Import via text"_s, text);
        if (!saves)
            return;
        app.click(u"Save"_s);
        app.waitFor(u"Import file"_s);
        QTest::qWait(500);
    };
}

std::function<void(App &)> importFile(const QString &name, const QByteArray &content) {
    return [name, content](App &app) {
        const QTemporaryDir folder;
        QFile file(folder.filePath(name));
        if (!file.open(QFile::WriteOnly) || file.write(content) != content.size())
            qFatal("The file can't be written");
        file.close();
        filePortal().keepsWaiting = false;
        filePortal().file = file.fileName();
        openOverrides(app);
        app.click(u"Import file"_s);
        QTest::qWait(500);
    };
}

void openApiAccess(App &app) {
    openSettings(app);
    press(app, u"API access"_s);
    app.waitFor(u"Domain fronting"_s);
}

// The menu of a method, the first of which has the number 1.
std::function<void(App &)> methodMenu(int number, const QString &chosen = {}) {
    return [number, chosen](App &app) {
        openApiAccess(app);
        QList<QQuickItem *> buttons = app.items(u"IconButton"_s);
        buttons.removeIf([](const QQuickItem *button) {
            return button->property("text").toString() != u"More actions";
        });
        app.click(buttons.at(number - 1));
        app.waitFor(u"Test"_s);
        if (!chosen.isEmpty())
            app.click(chosen, QAccessible::MenuItem);
        QTest::qWait(500);
    };
}

std::function<void(App &)> newMethod(Qt::Key type = Qt::Key_Home) {
    return [type](App &app) {
        openApiAccess(app);
        app.click(u"Add"_s);
        app.waitFor(u"Add method"_s);
        QTest::qWait(300);
        if (type == Qt::Key_Home)
            return;
        app.control(u"Type"_s)->forceActiveFocus(Qt::TabFocusReason);
        app.press(type);
    };
}

// In the small window the pictures of the Electron app are scrolled to what has the focus.
std::function<void(App &)> scrolledWhenSmall(qreal contentY) {
    return [contentY](App &app) {
        if (app.window.width() < 700)
            app.items(u"PageFrame"_s).last()->setProperty("contentY", contentY);
    };
}

// Opens the list of a row with the mouse. It has to do that again after the window has another size.
std::function<void(App &)> openList(const QString &name, qreal contentY) {
    return [name, contentY](App &app) {
        scrolledWhenSmall(contentY)(app);
        for (const auto *row : app.items(u"SelectRow"_s)) {
            if (row->property("menu").value<QObject *>()->property("opened").toBool())
                app.click(name, QAccessible::ComboBox);
        }
        QTest::qWait(600);
        app.click(name, QAccessible::ComboBox);
        QTest::qWait(300);
    };
}

void fillMethod(App &app) {
    newMethod()(app);
    app.fill(u"Name"_s, u"Shadow"_s);
    app.fill(u"Server"_s, u"192.0.2.82"_s);
    app.fill(u"Port"_s, u"8388"_s);
    app.fill(u"Password"_s, u"password"_s);
}

std::function<void(App &)> testedMethod(bool isReachable, bool isAnswered = true) {
    return [isReachable, isAnswered](App &app) {
        fillMethod(app);
        app.service.control(u"set"_s,
                            {{u"name"_s, u"working_proxies"_s}, {u"value"_s, isReachable}});
        if (!isAnswered)
            app.service.holdNext(u"TestCustomApiAccessMethod"_s, 5);
        app.click(u"Add"_s);
        QTest::qWait(1000);
    };
}

void openInterface(App &app) {
    openSettings(app);
    press(app, u"User interface settings"_s);
    app.waitFor(u"Notifications"_s);
}

void openLanguages(App &app) {
    openInterface(app);
    app.click(u"Language"_s);
    app.waitFor(u"Deutsch"_s);
    QTest::qWait(300);
}

void openAppInfo(App &app) {
    openSettings(app);
    press(app, u"App info"_s);
    app.waitFor(u"Beta program"_s);
}

// The service comes back with another version.
void restartAs(App &app, const QString &version) {
    app.service.control(u"set"_s, {{u"name"_s, u"version"_s}, {u"value"_s, version}});
    app.session.client.giveUp(u"a picture"_s);
    app.session.client.open();
    QTest::qWait(1000);
}

void openChanges(App &app) {
    openAppInfo(app);
    app.click(u"What’s new"_s);
    app.waitFor(u"2026.5"_s);
    QTest::qWait(300);
}

const auto inGerman = [](PreferenceValues &values) { values.preferredLocale = u"de"_s; };

std::function<void(App &)> explained(const std::function<void(App &)> &steps, int number) {
    return [steps, number](App &app) {
        steps(app);
        scrollAndClick(app, app.items(u"InfoButton"_s).at(number - 1));
        app.waitFor(u"Got it!"_s);
    };
}

std::function<void(App &)> part(int number) {
    return [number](App &app) { scrollTo(app, number); };
}

std::function<void(App &)> openRow(const QString &row, const QString &pressed = {}) {
    return [row, pressed](App &app) {
        openSettings(app);
        press(app, row);
        QTest::qWait(600);
        if (!pressed.isEmpty())
            press(app, pressed);
    };
}

std::function<void(App &)> antiCensorship(const QString &pressed = {}) {
    return [pressed](App &app) {
        openVpnSettings(app);
        press(app, u"Anti-censorship"_s);
        app.waitFor(u"Method"_s);
        if (!pressed.isEmpty())
            press(app, pressed);
    };
}

// `typed` goes into "Custom".
std::function<void(App &)> port(const QString &page, const QString &pressed = {},
                                const QString &typed = {}) {
    return [=](App &app) {
        antiCensorship(page)(app);
        app.waitFor(u"Port"_s);
        QTest::qWait(600);
        if (!pressed.isEmpty())
            press(app, pressed);
        if (typed.isEmpty())
            return;
        app.control(u"Custom"_s, QAccessible::EditableText)->forceActiveFocus(Qt::TabFocusReason);
        app.type(typed);
        app.press(Qt::Key_Return);
        QTest::qWait(300);
    };
}

} // namespace

const QList<PagePicture> &settingsPictures() {
    static const auto entry = u"Long entry with a path: /"_s + QString(150, u'x') + u".\n"_s;
    static const auto longChanges = u"First change.\n"_s + entry.repeated(12) + u"Last change."_s;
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
             app.waitFor(u"Not saved. The settings from before still apply."_s);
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
        {u"S30_default"_s, u"logged-in"_s, openVpnSettings},
        {u"S30_default-part2"_s, u"logged-in"_s, openVpnSettings, part(2)},
        {u"S30_blockers-open"_s, u"logged-in"_s, vpnSettings({blockers})},
        {u"S30_blockers-open-part2"_s, u"logged-in"_s, vpnSettings({blockers}), part(2)},
        {u"S30_blockers-on"_s, u"dns-blockers"_s, vpnSettings({blockers})},
        {u"S30_custom-dns"_s, u"custom-dns"_s, openVpnSettings},
        {u"S30_custom-dns-part2"_s, u"custom-dns"_s, openVpnSettings, part(2)},
        {u"S30_custom-dns-add"_s, u"custom-dns"_s, vpnSettings({u"Add a server"_s})},
        {u"S30_custom-dns-double"_s, u"custom-dns"_s,
         vpnSettings({u"Add a server"_s}, u"9.9.9.9"_s)},
        {u"S30_custom-dns-edit"_s, u"custom-dns"_s, vpnSettings({u"192.0.2.53"_s})},
        {u"S30_custom-dns-first"_s, u"logged-in"_s, vpnSettings({customDns})},
        {u"S30_custom-dns-invalid"_s, u"logged-in"_s, vpnSettings({customDns}, u"nonsense"_s)},
        {u"S30_custom-dns-private"_s, u"logged-in"_s, vpnSettings({customDns}, u"192.168.1.1"_s)},
        {u"S30_info-dns-blockers"_s, u"logged-in"_s, explained(openVpnSettings, 1)},
        {u"S30_info-ipv6"_s, u"logged-in"_s, explained(openVpnSettings, 2)},
        {u"S30_info-kill-switch"_s, u"logged-in"_s, explained(openVpnSettings, 3)},
        {u"S30_info-quantum"_s, u"logged-in"_s, explained(openVpnSettings, 4)},
        {u"S30_info-ip-version"_s, u"logged-in"_s, explained(openVpnSettings, 5)},
        {u"S30_info-malware"_s, u"logged-in"_s, explained(vpnSettings({blockers}), 1)},
        {u"S30_mtu-invalid"_s, u"logged-in"_s,
         [](App &app) {
             openVpnSettings(app);
             app.control(u"MTU"_s, QAccessible::EditableText)->forceActiveFocus(Qt::TabFocusReason);
             app.type(u"99"_s);
         },
         scrollToEnd},
        {u"S30_mtu-set"_s, u"connected-with-features"_s, openVpnSettings, scrollToEnd},
        {u"S31_off"_s, u"logged-in"_s, openRow(u"DAITA"_s)},
        {u"S31_on"_s, u"connected-with-features"_s, openRow(u"DAITA"_s)},
        {u"S31_second-slide"_s, u"logged-in"_s, openRow(u"DAITA"_s, u"Next slide"_s)},
        {u"S32_when-needed"_s, u"logged-in"_s, openRow(u"Multihop"_s)},
        {u"S32_always"_s, u"multihop"_s, openRow(u"Multihop"_s)},
        {u"S32_never"_s, u"logged-in"_s, openRow(u"Multihop"_s, u"Never"_s)},
        {u"S33_automatic"_s, u"logged-in"_s, antiCensorship()},
        {u"S33_automatic-part2"_s, u"logged-in"_s, antiCensorship(), part(2)},
        {u"S33_none"_s, u"logged-in"_s, antiCensorship(u"None"_s), scrollToEnd},
        {u"S33_quic"_s, u"connected-with-features"_s, antiCensorship()},
        {u"S34_automatic"_s, u"logged-in"_s, port(u"WireGuard port settings"_s)},
        {u"S34_port-51820"_s, u"logged-in"_s, port(u"WireGuard port settings"_s, u"51820"_s)},
        {u"S34_custom"_s, u"logged-in"_s, port(u"WireGuard port settings"_s, {}, u"5000"_s)},
        {u"S34_custom-invalid"_s, u"logged-in"_s, port(u"WireGuard port settings"_s, {}, u"1"_s)},
        {u"S34_info"_s, u"logged-in"_s, explained(port(u"WireGuard port settings"_s), 1)},
        {u"S35_automatic"_s, u"logged-in"_s, port(u"LWO settings"_s)},
        {u"S35_custom"_s, u"logged-in"_s, port(u"LWO settings"_s, {}, u"5000"_s)},
        {u"S35_info"_s, u"logged-in"_s, explained(port(u"LWO settings"_s), 1)},
        {u"S36_automatic"_s, u"logged-in"_s, port(u"Shadowsocks settings"_s)},
        {u"S36_custom"_s, u"logged-in"_s, port(u"Shadowsocks settings"_s, {}, u"5000"_s)},
        {u"S36_custom-invalid"_s, u"logged-in"_s, port(u"Shadowsocks settings"_s, {}, u"99999"_s)},
        {u"S37_automatic"_s, u"logged-in"_s, port(u"UDP-over-TCP settings"_s)},
        {u"S37_port-443"_s, u"logged-in"_s, port(u"UDP-over-TCP settings"_s, u"443"_s)},
        {u"S37_info"_s, u"logged-in"_s, explained(port(u"UDP-over-TCP settings"_s), 1)},
        {u"S40_none"_s, u"logged-in"_s, openOverrides},
        {u"S40_active"_s, u"overrides"_s, openOverrides},
        {u"S40_info"_s, u"logged-in"_s, explained(openOverrides, 1)},
        {u"S40_question-clear"_s, u"overrides"_s,
         [](App &app) {
             openOverrides(app);
             app.click(u"Clear all overrides"_s);
         }},
        {u"S40_text-imported"_s, u"logged-in"_s, importText(noAddresses, true)},
        {u"S40_text-failed"_s, u"logged-in"_s, importText(u"nonsense"_s, true)},
        {u"S40_file-imported"_s, u"logged-in"_s,
         importFile(u"overrides.json"_s, noAddresses.toUtf8())},
        {u"S40_file-failed"_s, u"logged-in"_s, importFile(u"broken.json"_s, "nonsense")},
        {u"S40_long-name"_s, u"overrides"_s,
         importFile(u"<b>"_s + QString(160, u'x') + u".json"_s, "nonsense")},
        {u"S40_importing"_s, u"logged-in"_s,
         [](App &app) {
             app.service.holdNext(u"ApplyJsonSettings"_s, 5);
             importText(noAddresses, true)(app);
         }},
        {u"S41_empty"_s, u"logged-in"_s, importText({}, false)},
        {u"S41_filled"_s, u"logged-in"_s, importText(noAddresses, false)},
        {u"S42_default"_s, u"logged-in"_s, openApiAccess},
        {u"S42_own-methods"_s, u"api-methods"_s, openApiAccess},
        {u"S42_switched-off"_s, u"logged-in"_s,
         [](App &app) {
             openApiAccess(app);
             app.click(u"Mullvad Bridges"_s, QAccessible::CheckBox);
             QTest::qWait(300);
         }},
        {u"S42_info"_s, u"logged-in"_s, explained(openApiAccess, 1)},
        {u"S42_info-direct"_s, u"logged-in"_s, explained(openApiAccess, 2)},
        {u"S42_info-bridges"_s, u"logged-in"_s, explained(openApiAccess, 3)},
        {u"S42_info-encrypted-dns"_s, u"logged-in"_s, explained(openApiAccess, 4)},
        {u"S42_info-domain-fronting"_s, u"logged-in"_s, explained(openApiAccess, 5)},
        {u"S42_menu"_s, u"logged-in"_s, methodMenu(2)},
        {u"S42_menu-in-use"_s, u"logged-in"_s, methodMenu(1)},
        {u"S42_menu-own-method"_s, u"api-methods"_s, methodMenu(5)},
        {u"S42_question-delete"_s, u"api-methods"_s, methodMenu(5, u"Delete"_s)},
        {u"S42_reachable"_s, u"logged-in"_s, methodMenu(2, u"Test"_s)},
        {u"S42_unreachable"_s, u"logged-in"_s,
         [](App &app) {
             app.service.control(u"set"_s,
                                 {{u"name"_s, u"working_proxies"_s}, {u"value"_s, false}});
             methodMenu(2, u"Test"_s)(app);
         }},
        {u"S42_testing"_s, u"logged-in"_s,
         [](App &app) {
             app.service.holdNext(u"TestApiAccessMethodById"_s, 5);
             methodMenu(2, u"Test"_s)(app);
         }},
        {u"S43_shadowsocks"_s, u"logged-in"_s, newMethod()},
        {u"S43_shadowsocks-part2"_s, u"logged-in"_s, newMethod(), part(2)},
        {u"S43_shadowsocks-filled"_s, u"logged-in"_s, fillMethod, scrolledWhenSmall(66)},
        {u"S43_remote"_s, u"logged-in"_s, newMethod(Qt::Key_Down)},
        {u"S43_remote-with-login"_s, u"logged-in"_s,
         [](App &app) {
             newMethod(Qt::Key_Down)(app);
             press(app, u"Authentication"_s);
         },
         scrolledWhenSmall(123)},
        {u"S43_remote-with-login-part2"_s, u"logged-in"_s,
         [](App &app) {
             newMethod(Qt::Key_Down)(app);
             press(app, u"Authentication"_s);
         },
         part(2)},
        {u"S43_local"_s, u"logged-in"_s, newMethod(Qt::Key_End)},
        {u"S43_local-part2"_s, u"logged-in"_s, newMethod(Qt::Key_End), part(2)},
        {u"S43_info-local-first"_s, u"logged-in"_s, explained(newMethod(Qt::Key_End), 1)},
        {u"S43_info-local-second"_s, u"logged-in"_s, explained(newMethod(Qt::Key_End), 2),
         scrolledWhenSmall(15)},
        {u"S43_type-open"_s, u"logged-in"_s, newMethod(), openList(u"Type"_s, 0)},
        {u"S43_cipher-open"_s, u"logged-in"_s, newMethod(), openList(u"Cipher"_s, 178)},
        {u"S43_edit-local"_s, u"api-methods"_s, methodMenu(5, u"Edit"_s)},
        {u"S43_edit-remote"_s, u"api-methods"_s, methodMenu(6, u"Edit"_s)},
        {u"S43_edit-shadowsocks"_s, u"api-methods"_s, methodMenu(7, u"Edit"_s)},
        {u"S43_bad-server"_s, u"logged-in"_s,
         [](App &app) {
             fillMethod(app);
             app.click(u"Server"_s, QAccessible::EditableText);
             app.press(Qt::Key_A, Qt::ControlModifier);
             app.type(u"nonsense"_s);
             app.press(Qt::Key_Tab);
         },
         scrolledWhenSmall(66)},
        {u"S43_name-taken"_s, u"api-methods"_s,
         [](App &app) {
             fillMethod(app);
             app.click(u"Name"_s, QAccessible::EditableText);
             app.press(Qt::Key_A, Qt::ControlModifier);
             app.type(u"Remote"_s);
             app.press(Qt::Key_Tab);
         },
         scrolledWhenSmall(58)},
        {u"S43_testing"_s, u"logged-in"_s, testedMethod(true, false), scrolledWhenSmall(66)},
        {u"S43_reachable"_s, u"logged-in"_s, testedMethod(true), scrolledWhenSmall(66)},
        {u"S43_unreachable"_s, u"logged-in"_s, testedMethod(false), scrolledWhenSmall(66)},
        {u"S43_method-gone"_s, u"logged-in"_s,
         [](App &app) {
             app.session.navigation.push(Route::EditApiAccessMethods, {{u"id"_s, u"nonsense"_s}});
             app.waitFor(u"Failed to open method"_s);
             QTest::qWait(300);
         }},
        {u"S45_default"_s, u"logged-in"_s, openInterface},
        {.name = u"S45_all-on"_s,
         .scene = u"logged-in"_s,
         .steps = openInterface,
         .preferences =
             [](PreferenceValues &values) {
                 values.monochromaticIcon = true;
                 values.enableSystemNotifications = false;
             }},
        {u"S46_default"_s, u"logged-in"_s, openLanguages},
        {u"S46_default-part2"_s, u"logged-in"_s, openLanguages, part(2)},
        {u"S46_default-part3"_s, u"logged-in"_s, openLanguages, part(3)},
        {u"S46_german"_s, u"logged-in"_s,
         [](App &app) {
             openLanguages(app);
             app.click(u"Deutsch"_s);
             QTest::qWait(500);
         }},
        {.name = u"S46_main-in-german"_s,
         .scene = u"connected"_s,
         .steps = [](App &) {},
         .preferences = inGerman},
        {.name = u"S46_settings-in-german"_s,
         .scene = u"connected"_s,
         .steps =
             [](App &app) {
                 app.click(u"Einstellungen"_s, QAccessible::Button);
                 QTest::qWait(500);
             },
         .preferences = inGerman},
        {u"S47_default"_s, u"logged-in"_s, openAppInfo},
        {u"S47_update"_s, u"upgrade-available"_s, openAppInfo},
        {u"S47_beta-program"_s, u"logged-in"_s,
         [](App &app) {
             openAppInfo(app);
             app.click(u"Beta program"_s, QAccessible::CheckBox);
             QTest::qWait(300);
         }},
        {.name = u"S47_beta-version"_s,
         .scene = u"logged-in"_s,
         .steps =
             [](App &app) {
                 restartAs(app, u"2026.5-beta1"_s);
                 app.preferences.change(
                     [](auto &values) { values.changelogDisplayedForVersion = {}; });
                 openAppInfo(app);
             },
         .version = u"2026.5-beta1"_s},
        {u"S47_out-of-sync"_s, u"logged-in"_s,
         [](App &app) {
             restartAs(app, u"2026.4"_s);
             openAppInfo(app);
         }},
        {u"S48_default"_s, u"logged-in"_s, openChanges},
        {.name = u"S48_no-changes"_s, .scene = u"logged-in"_s, .steps = openChanges, .changes = {}},
        {.name = u"S48_short"_s,
         .scene = u"logged-in"_s,
         .steps = openChanges,
         .changes = u"Faster."_s},
        {.name = u"S48_long"_s,
         .scene = u"logged-in"_s,
         .steps = openChanges,
         .changes = longChanges},
        {.name = u"S48_long-part2"_s,
         .scene = u"logged-in"_s,
         .steps = openChanges,
         .atEachSize = scrollToEnd,
         .changes = longChanges},
    };
    return all;
}

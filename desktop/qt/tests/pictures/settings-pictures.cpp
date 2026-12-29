// SPDX-License-Identifier: GPL-3.0-or-later
#include "settings-pictures.h"

#include "file-portal.h"

#include <QTemporaryDir>

using namespace Qt::StringLiterals;
using namespace krtek;

namespace {

using App = AppForTests;

const auto blockers = u"DNS content blockers"_s;
const auto customDns = u"Use custom DNS server"_s;
const auto noAddresses = u"{ \"relay_overrides\": [] }"_s;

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
        const PortalOnBus portal;
        portal.portal->file = file.fileName();
        openOverrides(app);
        app.click(u"Import file"_s);
        QTest::qWait(500);
    };
}

std::function<void(App &)> explained(const std::function<void(App &)> &steps, int number) {
    return [steps, number](App &app) {
        steps(app);
        auto *button = app.items(u"InfoButton"_s).at(number - 1);
        button->forceActiveFocus(Qt::TabFocusReason);
        app.press(Qt::Key_Space);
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
        {u"S33_none"_s, u"logged-in"_s, antiCensorship(u"None"_s), part(1)},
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
        {u"S41_empty"_s, u"logged-in"_s, importText({}, false)},
        {u"S41_filled"_s, u"logged-in"_s, importText(noAddresses, false)},
    };
    return all;
}

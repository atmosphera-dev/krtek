// SPDX-License-Identifier: GPL-3.0-or-later
// Ping, DNS check and the privacy policy as the user sees them. From test/e2e/mocked/tools. A script
// stands in for `ping`, so nothing is sent.
#include "network-app.h"

#include <QDir>
#include <QFile>
#include <QJsonArray>
#include <QTemporaryDir>

using namespace Qt::StringLiterals;
using namespace krtek;

namespace {

const QString target = u"IP address or hostname"_s;
const QString domain = u"Domain name"_s;

QJsonObject answer(const QJsonObject &change = {}) {
    return changed(QJsonObject{{u"outcome"_s, u"RESPONSE"_s},
                               {u"response_code"_s, 0},
                               {u"latency_ms"_s, 23},
                               {u"server"_s, u"192.168.1.1"_s},
                               {u"addresses"_s, QJsonArray{u"192.168.1.20"_s}},
                               {u"route"_s, QJsonObject{{u"kind"_s, u"SYSTEM_DNS_DIRECT"_s},
                                                        {u"interface_name"_s, u"eth0"_s}}}},
                   change);
}

void check(NetworkApp &app, const QJsonArray &answers) {
    app.service.control(u"answer"_s, {{u"call"_s, u"RunDnsCheck"_s},
                                      {u"type"_s, u"DnsCheckResponse"_s},
                                      {u"value"_s, QJsonObject{{u"answers"_s, answers}}}});
    app.enter(domain, u"nas.home.arpa"_s);
    app.push(u"Check"_s);
}

void answerRoute(NetworkApp &app, const QJsonObject &route) {
    app.service.control(u"answer"_s, {{u"call"_s, u"InspectPingRoute"_s},
                                      {u"type"_s, u"ToolRouteInfo"_s},
                                      {u"value"_s, route},
                                      {u"times"_s, 20}});
}

// A line on the page that can be seen.
const QQuickItem *lineWith(NetworkApp &app, const QString &text) {
    app.window.grabWindow();
    for (const auto *item : app.items(u"UiText"_s)) {
        if (item->property("text").toString() == text && item->opacity() > 0)
            return item;
    }
    return nullptr;
}

} // namespace

class ToolsWindowTest : public QObject {
    Q_OBJECT

private slots:
    void pingsFourTimesAndShowsTheWay() {
        NetworkApp app(
            {.scene = u"tunnel-connected"_s, .pingProgram = script("echo 'time=21.6 ms'")});
        app.open(Route::Ping);
        QVERIFY(app.pageText().contains(u"No probe yet"_s));
        app.enter(target, u"10.8.0.1"_s);
        app.takeAnnouncements();
        app.press(Qt::Key_Return);
        QTRY_VERIFY(app.pageText().contains(u"4 sent / 4 received / 0% loss"_s));
        const QString page = app.pageText();
        for (const auto &text : {u"avg 21.6 ms"_s, u"seq=4"_s, u"21.6 ms"_s, u"Resolved IP"_s,
                                 u"WireGuard tunnel"_s, u"Routed range: 10.8.0.0/24"_s})
            QVERIFY2(page.contains(text), qPrintable(page));
        const QString spoken = app.takeAnnouncements().join(u'\n');
        QVERIFY2(spoken.contains(u"WireGuard tunnel"_s), qPrintable(spoken));
        QVERIFY2(spoken.contains(u"4 sent / 4 received / 0% loss"_s), qPrintable(spoken));
        // The keyboard stays where it was.
        QCOMPARE(app.focusName(), target);
    }

    void sendsNothingWhenTheWayIsBlocked() {
        NetworkApp app({.scene = u"logged-in"_s, .pingProgram = script("echo 'time=21.6 ms'")});
        answerRoute(app, {{u"kind"_s, u"BLOCKED"_s},
                          {u"block_reason"_s, u"WIREGUARD_OFF"_s},
                          {u"range"_s, u"192.168.0.0/16"_s}});
        app.open(Route::Ping);
        app.enter(target, u"192.168.1.20"_s);
        app.push(u"Ping"_s);
        QTRY_VERIFY(app.pageText().contains(u"0 sent"_s));
        QVERIFY(app.pageText().contains(u"Nothing sent. WireGuard is off."_s));
        QVERIFY(!app.pageText().contains(u"seq="_s));
    }

    void keepsTheButtonInPlaceWhileItRuns() {
        NetworkApp app({.scene = u"logged-in"_s, .pingProgram = script(waiting)});
        app.open(Route::Ping);
        for (const auto &size : bothSizes) {
            QFile::remove(m_folder.filePath(u"ping.count"_s));
            app.resize(size);
            const auto place = [&app](const QString &name) {
                return app.onPage(name)->mapRectToScene(app.onPage(name)->boundingRect());
            };
            app.enter(target, u"not an address!"_s);
            const auto expected = place(u"Ping"_s);
            app.push(u"Ping"_s);
            const QString invalid = u"Enter an IP address or hostname."_s;
            QTRY_VERIFY(app.has(invalid));
            QCOMPARE(place(u"Ping"_s), expected);
            app.enter(invalid, u"192.168.1.20"_s);
            app.push(u"Ping"_s);
            QTRY_VERIFY(app.has(u"Stop"_s));
            QCOMPARE(place(u"Stop"_s), expected);
            QCOMPARE(app.focusName(), u"Stop"_s);
            for (int number = 1; number <= 4; ++number) {
                goOn(number);
                QTRY_VERIFY(app.pageText().contains(u"seq=%1"_s.arg(number)));
                QCOMPARE(place(number < 4 ? u"Stop"_s : u"Ping"_s), expected);
            }
            QTRY_VERIFY(app.pageText().contains(u"4 sent"_s));
            app.scrollOn();
            QCOMPARE(place(u"Ping"_s), expected);
            QCOMPARE(app.stickingOut(), QStringList());
            app.push(u"Ping"_s);
            QTRY_VERIFY(!app.pageText().contains(u"seq="_s));
            QCOMPARE(place(u"Stop"_s), expected);
            app.push(u"Stop"_s);
            QTRY_VERIFY(app.has(u"Ping"_s, QAccessible::Button));
        }
    }

    void saysWhichWayThePacketsBeforeAChangeWent() {
        for (const auto &size : bothSizes) {
            NetworkApp app({.scene = u"logged-in"_s, .pingProgram = script(waiting)});
            app.resize(size);
            app.open(Route::Ping);
            app.enter(target, u"192.0.2.10"_s);
            app.push(u"Ping"_s);
            goOn(1);
            QTRY_VERIFY(lineWith(app, u"seq=1"_s));
            const auto distance = [&app](const QString &from, const QString &to) {
                return lineWith(app, to)->mapToScene({}).y() -
                       lineWith(app, from)->mapToScene({}).y();
            };
            const auto before = distance(u"Resolved IP"_s, u"seq=1"_s);
            const QString change = u"The network changed: Mullvad VPN"_s;
            const QString first = u"Direct (no VPN)"_s;
            const auto linesWithFirst = [&] {
                return std::ranges::count_if(
                    app.items(u"Note"_s), [&first](const QQuickItem *item) {
                        return item->property("text").toString() == first && item->opacity() > 0;
                    });
            };
            QCOMPARE(linesWithFirst(), 0);
            QVERIFY(!app.has(change));
            // It changes while the second packet is on its way.
            app.showScene(u"connected"_s);
            goOn(2);
            QTRY_VERIFY(lineWith(app, change));
            QCOMPARE(linesWithFirst(), 1);
            QCOMPARE(distance(u"Resolved IP"_s, u"seq=1"_s), before);
            QVERIFY(distance(first, u"seq=1"_s) > 0);
            QVERIFY(distance(u"seq=1"_s, change) > 0);
            QCOMPARE(app.stickingOut(), QStringList());
        }
    }

    void keepsWhatCameInWhenItIsStopped() {
        NetworkApp app({.scene = u"logged-in"_s, .pingProgram = script(waiting)});
        app.open(Route::Ping);
        app.enter(target, u"192.168.1.20"_s);
        app.push(u"Ping"_s);
        goOn(1);
        QTRY_VERIFY(app.pageText().contains(u"seq=1"_s));
        app.push(u"Stop"_s);
        QTRY_VERIFY(app.pageText().contains(u"1 sent / 1 received / 0% loss"_s));
        QVERIFY(app.has(u"Ping"_s, QAccessible::Button));
    }

    void saysWhyThereWasNoPing() {
        NetworkApp app({.scene = u"logged-in"_s, .pingProgram = script("echo 'time=21.6 ms'")});
        app.service.control(
            u"answer"_s,
            {{u"call"_s, u"RunDnsCheck"_s},
             {u"type"_s, u"DnsCheckResponse"_s},
             {u"value"_s,
              QJsonObject{{u"answers"_s, QJsonArray{answer({{u"response_code"_s, 3},
                                                            {u"addresses"_s, QJsonArray()}})}}}}});
        app.open(Route::Ping);
        app.enter(target, u"nowhere.home.arpa"_s);
        app.push(u"Ping"_s);
        QTRY_VERIFY(app.pageText().contains(u"The DNS server doesn’t know this name."_s));
        QVERIFY(app.pageText().contains(u"No ping sent"_s));
    }

    void explainsAServiceWithoutTheTools() {
        NetworkApp app(u"old-service"_s);
        for (const auto route : {Route::Ping, Route::DnsCheck}) {
            app.open(route);
            QVERIFY(app.pageText().contains(u"This is not available in this version yet."_s));
            QVERIFY(!app.onPage(route == Route::Ping ? target : domain)->isEnabled());
            QVERIFY(!app.onPage(route == Route::Ping ? u"Ping"_s : u"Check"_s)->isEnabled());
            app.press(Qt::Key_Escape);
            QTRY_COMPARE(app.route(), Route::Main);
        }
    }

    void showsBothAnswersTheServerAndTheWay() {
        NetworkApp app;
        app.open(Route::DnsCheck);
        app.takeAnnouncements();
        check(app,
              {answer(),
               answer({{u"ipv6"_s, true}, {u"addresses"_s, QJsonArray()}, {u"latency_ms"_s, 12}})});
        QTRY_VERIFY(app.pageText().contains(u"A (IPv4)\nNOERROR\n192.168.1.20"_s));
        const QString page = app.pageText();
        for (const auto &text : {u"AAAA (IPv6)\nNOERROR\nNo records"_s, u"Latency\n23 ms"_s,
                                 u"DNS server used\n192.168.1.1"_s, u"System DNS (direct)"_s})
            QVERIFY2(page.contains(text), qPrintable(page));
        QCOMPARE(page.count(u"DNS server used"_s), 1);
        const QString spoken = app.takeAnnouncements().join(u'\n');
        QVERIFY2(spoken.contains(u"192.168.1.20"_s), qPrintable(spoken));
    }

    void showsEachWayOfAQuestion() {
        NetworkApp app;
        app.open(Route::DnsCheck);
        const QJsonObject tunnel{{u"kind"_s, u"WIREGUARD_TUNNEL"_s},
                                 {u"interface_name"_s, u"wg-krtek"_s}};
        check(app,
              {answer(),
               answer({{u"ipv6"_s, true}, {u"server"_s, u"9.9.9.9"_s}, {u"route"_s, tunnel}})});
        QTRY_COMPARE(app.pageText().count(u"DNS server used"_s), 2);
    }

    void explainsFailedAnswers() {
        NetworkApp app;
        app.open(Route::DnsCheck);
        const QList<std::pair<int, QString>> codes{{3, u"NXDOMAIN\nDomain not found."_s},
                                                   {2, u"SERVFAIL\nThe server could not answer."_s},
                                                   {5, u"REFUSED"_s}};
        for (const auto &[code, text] : codes) {
            check(app, {answer({{u"response_code"_s, code}, {u"addresses"_s, QJsonArray()}})});
            QTRY_VERIFY(app.pageText().contains(text));
        }
        check(app, {answer({{u"outcome"_s, u"TIMEOUT"_s},
                            {u"response_code"_s, QJsonValue::Null},
                            {u"addresses"_s, QJsonArray()}})});
        QTRY_VERIFY(app.pageText().contains(u"Timeout\nNo reply from the server."_s));
    }

    void saysThatSplitDnsHasNowhereToAsk() {
        NetworkApp app;
        app.open(Route::DnsCheck);
        check(app,
              {answer({{u"outcome"_s, u"BLOCKED"_s},
                       {u"response_code"_s, QJsonValue::Null},
                       {u"latency_ms"_s, QJsonValue::Null},
                       {u"addresses"_s, QJsonArray()},
                       {u"server"_s, QJsonValue::Null},
                       {u"route"_s, QJsonObject{{u"kind"_s, u"BLOCKED"_s},
                                                {u"block_reason"_s, u"SPLIT_DNS_UNAVAILABLE"_s},
                                                {u"suffix"_s, u"home.arpa"_s}}}})});
        QTRY_VERIFY(app.pageText().contains(u"Split DNS matched home.arpa. Neither the local "
                                            "network nor WireGuard is active."_s));
        QVERIFY(app.pageText().contains(u"None - no query sent"_s));
        QVERIFY(app.pageText().contains(u"No route to the split DNS server."_s));
        QVERIFY(!app.pageText().contains(u"Latency"_s));
    }

    void waitsForTheAnswerWithoutLosingTheFocus() {
        NetworkApp app;
        app.open(Route::DnsCheck);
        app.enter(domain, u".lan"_s);
        const auto place = [&app] {
            auto *button = app.onPage(u"Check"_s);
            return button->mapRectToScene(button->boundingRect());
        };
        const auto expected = place();
        app.press(Qt::Key_Return);
        QTRY_VERIFY(app.has(u"Enter a domain name."_s));
        QCOMPARE(place(), expected);
        app.enter(u"Enter a domain name."_s, u"example.net"_s);
        app.service.holdNext(u"RunDnsCheck"_s);
        QVERIFY(app.tabTo(u"Check"_s));
        app.press(Qt::Key_Return);
        waitForCall(app.service, u"RunDnsCheck"_s);
        QVERIFY(app.pageText().contains(u"Finding route..."_s));
        QCOMPARE(app.focusName(), u"Check"_s);
        QCOMPARE(place(), expected);
        // A second press asks nothing.
        app.press(Qt::Key_Return);
        app.service.release(u"RunDnsCheck"_s);
        QTRY_VERIFY(app.pageText().contains(u"Answers"_s));
        QCOMPARE(app.service.takeCalls().count(u"RunDnsCheck"_s), 0);
        QCOMPARE(place(), expected);
    }

    void showsThePrivacyPolicy() {
        NetworkApp app;
        app.open(Route::PrivacyPolicy);
        QCOMPARE(app.focusName(), u"Privacy policy"_s);
        const QString text = app.pageText();
        QVERIFY(text.contains(u"Krtek does not track how you use the app"_s));
        QVERIFY(text.contains(u"Krtek doesn't fill in a report or upload your logs."_s));
        // The first sentence of a topic is bold without any markup in the text.
        QVERIFY(!text.contains(u'<'));
        app.push(u"Krtek on GitHub"_s);
        app.push(u"Mullvad’s privacy policy"_s);
        QTRY_COMPARE(app.openedLinks,
                     (QList<QUrl>{QUrl(u"https://github.com/atmosphera-dev/krtek"_s),
                                  QUrl(u"https://mullvad.net/help/privacy-policy/"_s)}));
        for (const auto &size : bothSizes) {
            app.resize(size);
            QCOMPARE(app.stickingOut(), QStringList());
        }
    }

private:
    // Each ping waits for `goOn` with its number.
    static constexpr auto waiting = "n=$(($(cat \"$0.count\" 2>/dev/null || echo 0) + 1))\n"
                                    "echo $n > \"$0.count\"\n"
                                    "while [ ! -e \"$0.go$n\" ]; do sleep 0.02; done\n"
                                    "rm \"$0.go$n\"\necho 'time=20 ms'";

    QString script(const QByteArray &commands) {
        const QString path = m_folder.filePath(u"ping"_s);
        for (const auto &name : QDir(m_folder.path()).entryList(QDir::Files))
            QFile::remove(m_folder.filePath(name));
        QFile file(path);
        if (!file.open(QIODevice::WriteOnly))
            qFatal("The script can't be written");
        file.write("#!/bin/sh\n" + commands + "\n");
        file.setPermissions(QFile::ReadOwner | QFile::WriteOwner | QFile::ExeOwner);
        return path;
    }
    void goOn(int number) {
        QFile file(m_folder.filePath(u"ping.go%1"_s.arg(number)));
        if (!file.open(QIODevice::WriteOnly))
            qFatal("The ping can't go on");
    }

    QTemporaryDir m_folder;
};

QTEST_MAIN(ToolsWindowTest)
#include "tst_tools-window.moc"

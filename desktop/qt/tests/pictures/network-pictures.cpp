// SPDX-License-Identifier: GPL-3.0-or-later
#include "network-pictures.h"

#include "shared-portal.h"

#include <QClipboard>
#include <QFile>
#include <QJsonArray>
#include <QTemporaryDir>

using namespace Qt::StringLiterals;
using namespace krtek;

namespace {

using App = NetworkApp;
using Steps = std::function<void(App &)>;

const QString key = u"CQkJCQkJCQkJCQkJCQkJCQkJCQkJCQkJCQkJCQkJCQk="_s;
constexpr bool isLong = true;

// What the user does.

Steps press(const QString &name, int number = 1) {
    return [=](App &app) { app.push(name, number); };
}

Steps fill(const QString &field, const QString &text, int number = 1) {
    return [=](App &app) { app.enter(field, text, number); };
}

Steps paste(const QString &field, const QString &text) {
    return [=](App &app) {
        app.push(field);
        QGuiApplication::clipboard()->setText(text);
        app.press(Qt::Key_V, Qt::ControlModifier);
    };
}

Steps hit(Qt::Key key) {
    return [=](App &app) { app.press(key); };
}

Steps answer(const QString &button) {
    return [=](App &app) { app.answer(button); };
}

Steps toTop() {
    return [](App &app) { app.scroll(0); };
}

// Until this is somewhere on the page or in the dialog.
Steps sees(const QString &text) {
    return [=](App &app) {
        const auto isThere = [&] {
            return app.pageText().contains(text) || app.dialogText().contains(text);
        };
        if (!QTest::qWaitFor(isThere, 20'000))
            qFatal("%ls doesn't come: %ls", qUtf16Printable(text),
                   qUtf16Printable(app.pageText() + app.dialogText()));
    };
}

// What the service does.

// `word`: what the service adds for programs.
Steps fail(const QString &call, const QString &word = {}, const QString &code = u"INTERNAL"_s) {
    return [=](App &app) {
        app.service.control(u"fail"_s,
                            {{u"call"_s, call},
                             {u"code"_s, code},
                             {u"details"_s, QString::fromLatin1(word.toUtf8().toBase64())},
                             {u"times"_s, 9}});
    };
}

Steps hold(const QString &call) {
    return [=](App &app) { app.service.holdNext(call, 5); };
}

Steps answerWith(const QString &call, const QString &type, const QJsonObject &value,
                 int times = 1) {
    return [=](App &app) {
        app.service.control(
            u"answer"_s,
            {{u"call"_s, call}, {u"type"_s, type}, {u"value"_s, value}, {u"times"_s, times}});
    };
}

Steps status(const QString &kind, const QJsonObject &value) {
    return [=](App &app) { app.sendStatus(kind, value); };
}

Steps operator+(const Steps &first, const Steps &second) {
    return [=](App &app) {
        first(app);
        second(app);
    };
}

// S17 WireGuard

// The row of the main page has another name with a tunnel.
void openWireGuard(App &app) {
    app.open({app.session.wireGuard.tunnel() ? u"Routed ranges"_s : u"Add WireGuard tunnel"_s});
}

const Steps wire = openWireGuard;
const QString pasteField = u"Configuration or Amnezia link"_s;
const QString review = u"Review configuration"_s;

QString profile(const QString &allowed = u"10.8.0.0/24, 192.168.0.0/16"_s,
                const QString &more = {}) {
    return u"[Interface]\nPrivateKey = %1\nAddress = 10.8.0.2/32\nDNS = 10.8.0.1\n%3\n[Peer]\n"
           "PublicKey = %1\nAllowedIPs = %2\nEndpoint = vpn.example.net:51820\n"_s.arg(key, allowed,
                                                                                       more);
}

Steps pasteTunnel(const QString &text) {
    return wire + press(u"Paste configuration or link"_s) + fill(pasteField, text);
}

Steps openReview(const QString &text = profile()) {
    return pasteTunnel(text) + press(review) + sees(u"Import WireGuard"_s);
}

Steps refused(const QString &reason, const QString &field = {}, const QString &fault = u"WRONG"_s) {
    return answerWith(
        u"PreviewHomeImport"_s, u"HomeImportResult"_s,
        {{u"refusal"_s,
          QJsonObject{{u"reason"_s, reason}, {u"field"_s, field}, {u"fault"_s, fault}}}});
}

Steps handshake(qint64 secondsAgo) {
    const QJsonObject network{{u"transport"_s, u"ETHERNET"_s},
                              {u"addresses"_s, QJsonArray{u"192.168.1.7/24"_s}}};
    return status(
        u"home_tunnel_status"_s,
        {{u"last_handshake_unix_seconds"_s, 1798459200 - secondsAgo}, {u"network"_s, network}});
}

// The files are those of the reference. Without one the dialog stays open.
Steps chooseFile(const QByteArray &contents, const QString &name = u"tunnel.conf"_s) {
    return [=](App &app) {
        static const QTemporaryDir folder;
        filePortal().keepsWaiting = contents.isEmpty();
        filePortal().file = folder.filePath(name);
        QFile file(folder.filePath(name));
        if (!file.open(QIODevice::WriteOnly) || file.write(contents) != contents.size())
            qFatal("The file can't be written");
        file.close();
        openWireGuard(app);
        app.push(u"Choose .conf or .vpn file"_s);
    };
}

QByteArray emptyPicture() {
    return QByteArray::fromBase64("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+"
                                  "M9QDwADhgGAWjR9awAAAABJRU5ErkJg"
                                  "gg==");
}

Steps five() {
    return fill(u"Private key"_s, key) + fill(u"Tunnel addresses"_s, u"10.8.0.2/32"_s) +
           fill(u"Peer public key"_s, key) + fill(u"Allowed IPs"_s, u"10.8.0.0/24"_s) +
           fill(u"Peer endpoint"_s, u"vpn.example.net:51820"_s);
}

QList<NetworkPicture> importPictures() {
    const Steps manual = wire + press(u"Enter manually"_s);
    QList<NetworkPicture> pictures{
        {u"S17_no-tunnel"_s, u"logged-in"_s, wire},
        {u"S17_no-tunnel-old-service"_s, u"old-service"_s, wire},
        {u"S17_unreadable"_s, u"unreadable-policy"_s, wire},
        {u"S17_invalid"_s, u"invalid-policy"_s, wire},
        {u"S17_paste-empty"_s, u"logged-in"_s, wire + press(u"Paste configuration or link"_s)},
        {u"S17_paste-filled"_s, u"logged-in"_s, pasteTunnel(profile())},
        {u"S17_paste-reading"_s, u"logged-in"_s,
         hold(u"PreviewHomeImport"_s) + pasteTunnel(profile()) + press(review) +
             sees(u"Reading configuration..."_s),
         isLong},
        {u"S17_paste-failed"_s, u"logged-in"_s,
         pasteTunnel(u"[Interface]"_s) + press(review) + sees(u"This is not a"_s)},
        {u"S17_paste-failed-setting"_s, u"logged-in"_s,
         refused(u"INVALID_FIELD"_s, u"Address"_s) + pasteTunnel(profile()) + press(review) +
             sees(u"has a wrong value"_s)},
        {u"S17_paste-failed-setting-missing"_s, u"logged-in"_s,
         refused(u"INVALID_FIELD"_s, u"Address"_s, u"MISSING"_s) + pasteTunnel(profile()) +
             press(review) + sees(u"is missing"_s)},
        {u"S17_paste-failed-setting-twice"_s, u"logged-in"_s,
         refused(u"INVALID_FIELD"_s, u"Address"_s, u"TWICE"_s) + pasteTunnel(profile()) +
             press(review) + sees(u"is there twice"_s)},
        {u"S17_paste-failed-service"_s, u"logged-in"_s,
         fail(u"PreviewHomeImport"_s) + pasteTunnel(profile()) + press(review) +
             sees(u"Couldn’t import"_s)},
        {u"S17_file-choosing"_s, u"logged-in"_s, chooseFile({})},
        {u"S17_file-failed"_s, u"logged-in"_s,
         chooseFile("This is no configuration.\n") + press(u"Choose another file"_s)},
        {u"S17_file-unreadable"_s, u"logged-in"_s,
         chooseFile(emptyPicture(), u"no-code.png"_s) + sees(u"There is no QR code"_s)},
        {u"S17_file-too-large"_s, u"logged-in"_s,
         chooseFile(QByteArray(70'000, '#')) + sees(u"too large"_s)},
        {u"S17_file-review"_s, u"logged-in"_s,
         chooseFile(profile().toUtf8()) + sees(u"Import WireGuard"_s), isLong},
        {u"S17_manual-empty"_s, u"logged-in"_s, manual, isLong},
        {u"S17_manual-filled"_s, u"logged-in"_s, manual + five(), isLong},
        {u"S17_manual-failed"_s, u"logged-in"_s,
         manual + five() + fill(u"Tunnel addresses"_s, u"nonsense"_s) + press(review) +
             sees(u"has a wrong value"_s)},
        {u"S17_review"_s, u"logged-in"_s, openReview(), isLong},
        {u"S17_review-default-route"_s, u"logged-in"_s, openReview(profile(u"0.0.0.0/0, ::/0"_s)),
         isLong},
        {u"S17_review-ignored-settings"_s, u"logged-in"_s,
         openReview(profile(u"10.8.0.0/24, 192.168.0.0/16"_s, u"PostUp = echo\nTable = off\n"_s)),
         isLong},
        {u"S17_review-outside-allowed"_s, u"logged-in"_s,
         openReview() + press(u"Add range"_s) + fill(u"Routed range"_s, u"172.16.0.0/12"_s, 3),
         isLong},
        {u"S17_review-bad-range"_s, u"logged-in"_s,
         openReview() + fill(u"Routed range"_s, u"10.8.0.0/99"_s)},
        {u"S17_review-duplicate-range"_s, u"logged-in"_s,
         openReview() + fill(u"Routed range"_s, u"192.168.0.0/16"_s), isLong},
        {u"S17_review-split-dns"_s, u"logged-in"_s,
         openReview() + press(u"Use for Split DNS"_s) + fill(u"Domain"_s, u"home.arpa"_s), isLong},
        {u"S17_review-replaces-split-dns"_s, u"split-dns-needs-attention"_s,
         openReview() + press(u"Use for Split DNS"_s), isLong},
        {u"S17_review-saving"_s, u"logged-in"_s,
         hold(u"ConfirmHomeImport"_s) + openReview() + press(u"Save"_s)},
        {u"S17_review-expired"_s, u"logged-in"_s,
         openReview() + [](App &app) { app.service.control(u"expire_draft"_s); } +
             press(u"Save"_s) + sees(u"expired"_s)},
        {u"S17_review-also-changed"_s, u"logged-in"_s,
         openReview() + fail(u"ConfirmHomeImport"_s, {}, u"ABORTED"_s) + press(u"Save"_s) +
             sees(u"also changed somewhere else"_s)},
        {u"S17_review-disk-full"_s, u"logged-in"_s,
         openReview() + fail(u"ConfirmHomeImport"_s, u"not_saved_disk_full"_s) + press(u"Save"_s) +
             sees(u"the disk is full"_s)},
        {u"S17_review-save-failed"_s, u"logged-in"_s,
         openReview() + fail(u"ConfirmHomeImport"_s) + press(u"Save"_s) + sees(u"Not saved"_s)},
    };
    for (const auto *reason : {"TOO_LARGE", "DAMAGED", "NEWER_FORMAT", "SUBSCRIPTION", "ADMIN_LINK",
                               "OTHER_PROTOCOL", "AMBIGUOUS", "INCOMPLETE"}) {
        const QString name = QString::fromLatin1(reason).toLower().replace(u'_', u'-');
        pictures << NetworkPicture{u"S17_paste-failed-"_s + name, u"logged-in"_s,
                                   refused(QString::fromLatin1(reason)) +
                                       pasteTunnel(u"vpn://example"_s) + press(review)};
    }
    return pictures;
}

// What the left column says after ten seconds without an answer.
NetworkPicture serviceDoesNotAnswer() {
    const Steps turnOn = [](App &app) {
        app.click(u"Mullvad"_s, QAccessible::CheckBox);
        if (!QTest::qWaitFor([&] { return app.session.connection.problem().has_value(); }, 20'000))
            qFatal("The app never gives up");
    };
    return {u"S00_notice-mullvad-not-turned-on"_s, u"logged-in"_s,
            fail(u"ConnectTunnel"_s, {}, u"UNAVAILABLE"_s) + turnOn};
}

QList<NetworkPicture> tunnelPictures() {
    const Steps askToDelete = wire + press(u"Delete"_s);
    const Steps useTunnel = press(u"Use WireGuard tunnel"_s);
    QList<NetworkPicture> pictures{
        {u"S17_tunnel-handshake-minutes"_s, u"tunnel-connected"_s,
         handshake(330) + wire + sees(u"5 min ago"_s)},
        {u"S17_tunnel-handshake-hours"_s, u"tunnel-connected"_s,
         handshake(7300) + wire + sees(u"2 h ago"_s)},
        {u"S17_tunnel-unprotected"_s, u"unprotected"_s, wire},
        {u"S17_tunnel-amnezia"_s, u"tunnel-amnezia"_s, wire},
        {u"S17_tunnel-long-names"_s, u"long-names"_s, wire, isLong},
        {u"S17_tunnel-saving"_s, u"tunnel-saved"_s,
         hold(u"SetLocalNetworkAccess"_s) + wire + useTunnel},
        {u"S17_tunnel-not-saved"_s, u"tunnel-saved"_s,
         fail(u"SetLocalNetworkAccess"_s) + wire + useTunnel +
             [](App &app) { app.waitFor(u"Not saved. The settings from before still apply."_s); }},
        {u"S17_tunnel-disk-full"_s, u"tunnel-saved"_s,
         fail(u"SetLocalNetworkAccess"_s, u"not_saved_disk_full"_s) + wire + useTunnel +
             [](App &app) {
                 app.waitFor(
                     u"Not saved: the disk is full. The settings from before still apply."_s);
             }},
        {u"S17_tunnel-damaged"_s, u"damaged-tunnel"_s, wire},
        {u"S17_tunnel-through-mullvad"_s, u"tunnel-waits-for-mullvad"_s,
         [](App &app) { app.click(u"Mullvad"_s, QAccessible::CheckBox); } + wire},
        {u"S17_question-delete"_s, u"tunnel-saved"_s, askToDelete},
        {u"S17_question-delete-split-dns"_s, u"split-dns"_s,
         askToDelete + answer(u"Delete"_s) + sees(u"Split DNS uses"_s)},
        {u"S17_question-delete-other-tunnel"_s, u"tunnel-saved"_s,
         askToDelete + [](App &app) { app.showScene(u"tunnel-replaced"_s); } + answer(u"Delete"_s) +
             sees(u"settings changed"_s)},
        {u"S17_question-delete-failed"_s, u"tunnel-saved"_s,
         askToDelete + fail(u"DeleteHomeTunnel"_s) + answer(u"Delete"_s) +
             sees(u"was not deleted"_s)},
        {u"S17_question-delete-disk-full"_s, u"tunnel-saved"_s,
         askToDelete + fail(u"DeleteHomeTunnel"_s, u"not_saved_disk_full"_s) + answer(u"Delete"_s) +
             sees(u"the disk is full"_s)},
        {u"S17_question-deleting"_s, u"tunnel-saved"_s,
         askToDelete + hold(u"DeleteHomeTunnel"_s) + answer(u"Delete"_s)},
    };
    for (const auto *name :
         {"saved", "connected", "connecting", "failed", "without-keys", "without-network",
          "waits-for-mullvad", "paused", "paused-on-ethernet", "with-conditions"}) {
        const QString scene = u"tunnel-"_s + QString::fromLatin1(name);
        pictures << NetworkPicture{u"S17_"_s + scene, scene, wire, scene == u"tunnel-connected"};
    }
    for (const auto *problem :
         {"keys-unreadable", "server-not-found", "no-network", "no-answer", "system-refused",
          "configuration-unusable", "mullvad-not-connected"}) {
        const QString scene = u"tunnel-problem-"_s + QString::fromLatin1(problem);
        pictures << NetworkPicture{u"S17_"_s + scene, scene, wire};
    }
    return pictures;
}

QList<NetworkPicture> rangesPictures() {
    const Steps ranges = wire + [](App &app) { app.open({u"Edit"_s}); };
    const QString field = u"Routed range"_s;
    const QString save = u"Save ranges"_s;
    return {
        {u"S18_unchanged"_s, u"tunnel-saved"_s, ranges},
        {u"S18_changed"_s, u"tunnel-saved"_s,
         ranges + press(u"Add range"_s) + fill(field, u"192.168.1.0/24"_s, 2)},
        {u"S18_bad-range"_s, u"tunnel-saved"_s,
         ranges + press(u"Add range"_s) + fill(field, u"nonsense"_s, 2)},
        {u"S18_default-route"_s, u"tunnel-saved"_s, ranges + fill(field, u"0.0.0.0/0"_s)},
        {u"S18_duplicate"_s, u"tunnel-saved"_s,
         ranges + press(u"Add range"_s) + fill(field, u"10.8.0.0/24"_s, 2) + press(save)},
        {u"S18_saving"_s, u"tunnel-saved"_s,
         ranges + hold(u"SetLocalNetworkAccess"_s) + fill(field, u"192.168.1.0/24"_s) +
             press(save)},
        {u"S18_not-saved"_s, u"tunnel-saved"_s,
         ranges + fail(u"SetLocalNetworkAccess"_s) + fill(field, u"192.168.1.0/24"_s) +
             press(save) + sees(u"Not saved"_s)},
        {u"S18_many"_s, u"long-names"_s, ranges, isLong},
    };
}

QList<NetworkPicture> autoSwitchPictures() {
    const Steps conditions = wire + [](App &app) { app.open({u"Auto-switch conditions"_s}); };
    const Steps enable = press(u"Enable conditional switching"_s);
    const Steps otherMode = press(u"Connect only on matching networks"_s);
    const Steps chooseWifi = [](App &app) {
        app.push(u"Network"_s, 2);
        app.choose(u"Wi-Fi name"_s);
        app.enter(u"Wi-Fi name"_s, u"Burrow"_s, 2);
    };
    return {
        {u"S19_off"_s, u"tunnel-saved"_s, conditions, isLong},
        {u"S19_paused"_s, u"tunnel-paused"_s, conditions, isLong},
        {u"S19_not-matching"_s, u"tunnel-with-conditions"_s, conditions, isLong},
        {u"S19_nothing-added"_s, u"tunnel-connected"_s, conditions + enable},
        {u"S19_changed"_s, u"tunnel-connected"_s,
         conditions + enable + press(u"Add current subnet (192.168.1.0/24)"_s), isLong},
        {u"S19_only-on-matching"_s, u"tunnel-paused"_s, conditions + otherMode},
        {u"S19_unfinished"_s, u"tunnel-paused"_s, conditions + press(u"Add group"_s) + toTop(),
         isLong},
        {u"S19_bad-range"_s, u"tunnel-paused"_s,
         conditions + fill(u"IP range"_s, u"nonsense"_s) + toTop(), isLong},
        {u"S19_already-added"_s, u"tunnel-paused"_s,
         conditions + press(u"Add group"_s) + chooseWifi + toTop(), isLong},
        {u"S19_at-home"_s, u"tunnel-paused-on-ethernet"_s, conditions, isLong},
        {u"S19_name-unknown"_s, u"tunnel-with-conditions"_s,
         status(u"home_tunnel_status"_s,
                {{u"last_handshake_unix_seconds"_s, QDateTime::currentSecsSinceEpoch()},
                 {u"network"_s, QJsonObject{{u"transport"_s, u"WIFI"_s},
                                            {u"addresses"_s, QJsonArray{u"192.168.1.7/24"_s}}}}}) +
             conditions,
         isLong},
        {u"S19_many"_s, u"tunnel-with-many-groups"_s, conditions, isLong},
        {u"S19_saving"_s, u"tunnel-paused"_s,
         conditions + hold(u"SetLocalNetworkAccess"_s) + otherMode + press(u"Save"_s)},
        {u"S19_not-saved"_s, u"tunnel-paused"_s,
         conditions + fail(u"SetLocalNetworkAccess"_s) + otherMode + press(u"Save"_s) +
             sees(u"Not saved"_s)},
        {u"S19_long-names"_s, u"long-names"_s, conditions, isLong},
        {u"S19_no-network"_s, u"tunnel-without-network"_s,
         status(u"home_tunnel_status"_s, {{u"waiting_for_network"_s, QJsonObject()}}) + conditions},
        {u"S19_no-observer"_s, u"tunnel-with-conditions"_s,
         status(u"local_network_status"_s,
                {{u"observer_available"_s, false},
                 {u"forwarding"_s, u"OFF"_s},
                 {u"current_wifi"_s, QJsonObject{{u"unknown"_s, u"PENDING"_s}}}}) +
             conditions},
    };
}

// S20 Local network sharing

Steps open(Route route) {
    return [=](App &app) { app.open(route); };
}

Steps scrollTo(const QString &text) {
    return [=](App &app) { app.scrollToText(text); };
}

QJsonObject localStatus(const QString &forwarding, const QJsonObject &more = {}) {
    return changed(QJsonObject{{u"observer_available"_s, true},
                               {u"forwarding"_s, forwarding},
                               {u"current_wifi"_s, QJsonObject{{u"unknown"_s, u"NOT_ON_WIFI"_s}}}},
                   more);
}

Steps local(const QString &forwarding, const QJsonObject &more = {}) {
    return status(u"local_network_status"_s, localStatus(forwarding, more));
}

QJsonObject unknownWifi(const QString &reason) {
    return {{u"current_wifi"_s, QJsonObject{{u"unknown"_s, reason}}}};
}

QList<NetworkPicture> localNetworkPictures() {
    const Steps lan = open(Route::LocalNetworkSharing);
    const QString excluded = u"Excluded apps skip local rules"_s;
    const QString closed = u"LOCAL_GUARD_CLOSED"_s;
    const Steps change = hold(u"SetLocalNetworkAccess"_s);
    const Steps refuse = fail(u"SetLocalNetworkAccess"_s);
    const QJsonArray otherStates{QJsonObject{{u"id"_s, u"00000000-0000-4000-8000-000000000001"_s},
                                             {u"state"_s, u"CONDITIONS_MET"_s}},
                                 QJsonObject{{u"id"_s, u"00000000-0000-4000-8000-000000000002"_s},
                                             {u"state"_s, u"INACTIVE"_s},
                                             {u"reason"_s, u"OBSERVER_UNAVAILABLE"_s}}};
    auto others = unknownWifi(u"PENDING"_s);
    others[u"observer_available"_s] = false;
    others[u"rules"_s] = otherStates;
    const Steps sharing = [](App &app) {
        app.service.control(u"change_settings"_s,
                            {{u"value"_s, QJsonObject{{u"allow_lan"_s, true}}}});
        app.click(u"Mullvad"_s, QAccessible::CheckBox);
        app.waitFor(u"Reconnect"_s);
    };
    QList<NetworkPicture> pictures{
        {u"S20_no-rules"_s, u"logged-in"_s, lan, isLong},
        {u"S20_rules"_s, u"rules"_s, lan, isLong},
        {u"S20_rule-states"_s, u"rule-states"_s, lan, isLong},
        {u"S20_how-it-works"_s, u"rules"_s, lan + press(u"How it works"_s), isLong},
        {u"S20_sharing-connected"_s, u"rules"_s, sharing + lan, isLong},
        {u"S20_question-enable"_s, u"logged-in"_s, lan + press(u"Local network rules"_s)},
        {u"S20_question-delete"_s, u"rules"_s, lan + press(u"Delete"_s)},
        {u"S20_question-delete-failed"_s, u"rules"_s,
         lan + press(u"Delete"_s) + refuse + answer(u"Delete"_s) + sees(u"Not saved"_s)},
        {u"S20_saving"_s, u"rules"_s, lan + change + press(excluded)},
        {u"S20_not-saved"_s, u"rules"_s,
         lan + refuse + press(excluded) + sees(u"Not saved"_s) + scrollTo(excluded)},
        {u"S20_unreadable"_s, u"unreadable-policy"_s, lan + scrollTo(excluded)},
        {u"S20_invalid"_s, u"invalid-policy"_s, lan + scrollTo(excluded)},
        {u"S20_rule-twice"_s, u"rule-twice"_s, lan, isLong},
        {u"S20_old-service"_s, u"old-service"_s, lan, isLong},
        {u"S20_long-names"_s, u"long-names"_s, lan, isLong},
        {u"S20_switched-off"_s, u"rules"_s, lan + press(u"Local network rules"_s), isLong},
        {u"S20_other-rule-states"_s, u"rules"_s, local(u"OFF"_s, others) + lan, isLong},
    };
    for (const auto *state : {"PAUSED_WHILE_CONNECTED", "FAILED", "NOT_AVAILABLE"}) {
        const QString forwarding = QString::fromLatin1(state);
        pictures << NetworkPicture{
            u"S20_status-"_s + forwarding.toLower().replace(u'_', u'-'), u"rules"_s,
            local(forwarding, {{u"local_guard"_s, closed}}) + lan + scrollTo(excluded)};
    }
    for (const auto *guard : {"BEST_EFFORT", "SEVERAL_CABLES"}) {
        const QString name = QString::fromLatin1(guard);
        pictures << NetworkPicture{
            u"S20_guard-"_s + name.toLower().replace(u'_', u'-'), u"rules"_s,
            local(u"ACTIVE"_s, {{u"local_guard"_s, u"LOCAL_GUARD_"_s + name}}) + lan +
                scrollTo(u"Best effort"_s)};
    }
    return pictures;
}

QList<NetworkPicture> rulePictures() {
    const Steps lan = open(Route::LocalNetworkSharing);
    const auto page = [](const QString &name, int number = 1) -> Steps {
        return press(name, number) + sees(u"Wi-Fi names (optional)"_s) +
               [](App &app) { QTRY_COMPARE(app.items(u"Page"_s).size(), 1); };
    };
    const Steps add = lan + page(u"Add rule"_s);
    const QString range = u"Local range"_s;
    const QString addName = u"Add Wi-Fi name"_s;
    const Steps save = press(u"Save rule"_s);
    const Steps useWifi = press(u"Use connected Wi-Fi"_s);
    return {
        {u"S21_new"_s, u"rules"_s, add, isLong},
        {u"S21_edit"_s, u"rules"_s, lan + page(u"Edit"_s, 2), isLong},
        {u"S21_several"_s, u"rules"_s,
         add + fill(u"Name"_s, u"Attic"_s) + paste(range, u"10.1.0.0/24, 10.2.0.0/24"_s) +
             press(addName) + fill(u"Wi-Fi name"_s, u"Attic"_s) + press(addName),
         isLong},
        {u"S21_invalid"_s, u"rules"_s, add + fill(range, u"8.8.8.0/24"_s) + save, isLong},
        {u"S21_host-bits"_s, u"rules"_s, add + fill(range, u"192.168.1.7/24"_s) + save, isLong},
        {u"S21_wifi-filled-in"_s, u"rules"_s, add + useWifi},
        {u"S21_wifi-none"_s, u"rules"_s, local(u"ACTIVE"_s) + add + useWifi},
        {u"S21_wifi-several"_s, u"rules"_s,
         local(u"ACTIVE"_s, unknownWifi(u"MULTIPLE_WIFI"_s)) + add + useWifi},
        {u"S21_wifi-waiting"_s, u"rules"_s,
         local(u"ACTIVE"_s, unknownWifi(u"PENDING"_s)) + add + useWifi},
        {u"S21_saving"_s, u"rules"_s,
         add + hold(u"SetLocalNetworkAccess"_s) + fill(range, u"10.1.0.0/24"_s) + save},
        {u"S21_not-saved"_s, u"rules"_s,
         add + fail(u"SetLocalNetworkAccess"_s) + fill(range, u"10.1.0.0/24"_s) + save +
             sees(u"Not saved"_s)},
        {u"S21_long-names"_s, u"long-names"_s, lan + page(u"Edit"_s, 2), isLong},
        {u"S21_sixteen-names"_s, u"rules"_s,
         add +
             [addName](App &app) {
                 for (int i = 0; i < 16; ++i)
                     app.push(addName);
             },
         isLong},
        {u"S21_split-dns-repair"_s, u"split-dns-without-connection"_s,
         open(Route::SplitDns) + press(u"Add local network rule"_s), isLong},
    };
}

// S22 to S24 Split DNS

QList<NetworkPicture> splitDnsPictures() {
    const Steps dns = open(Route::SplitDns);
    const Steps editor = dns + [](App &app) { app.open({u"Edit Split DNS"_s}); };
    const QString server = u"DNS server IP"_s;
    const QString domain = u"Domain"_s;
    const Steps use = press(u"Use Split DNS"_s);
    const Steps directly =
        editor + press(u"Connection"_s) + [](App &app) { app.choose(u"Local network directly"_s); };
    const QString twoWays = u"split-dns-both-ways"_s;
    QList<NetworkPicture> pictures{
        {u"S22_nothing-to-use"_s, u"logged-in"_s, dns},
        {u"S22_first-setup"_s, u"tunnel-connected"_s, dns, isLong},
        {u"S22_first-setup-tunnel-off"_s, u"tunnel-saved"_s, dns, isLong},
        {u"S22_first-setup-rule"_s, u"rules"_s, dns, isLong},
        {u"S22_without-connection"_s, u"split-dns-without-connection"_s, dns, isLong},
        {u"S22_on"_s, u"split-dns"_s, dns, isLong},
        {u"S22_at-home"_s, u"split-dns-at-home"_s, dns, isLong},
        {u"S22_at-home-public-dns"_s, u"split-dns-at-home-public-dns"_s, dns, isLong},
        {u"S22_off"_s, u"split-dns"_s, dns + use},
        {u"S22_both-ways"_s, twoWays, dns, isLong},
        {u"S22_needs-attention"_s, u"split-dns-needs-attention"_s, dns, isLong},
        {u"S22_blocked-same-domain"_s, u"split-dns-blocked-same-domain"_s, dns, isLong},
        {u"S22_blocked-one-label"_s, u"split-dns-blocked-one-label"_s, dns, isLong},
        {u"S22_blocked-earlier-lookups"_s, u"split-dns-blocked-earlier-lookups"_s, dns, isLong},
        {u"S22_saving"_s, u"split-dns"_s, dns + hold(u"SetLocalNetworkAccess"_s) + use},
        {u"S22_not-saved"_s, u"split-dns"_s,
         dns + fail(u"SetLocalNetworkAccess"_s) + use + sees(u"Not saved"_s)},
        {u"S23_unchanged"_s, u"split-dns"_s, editor, isLong},
        {u"S23_two-domains"_s, u"split-dns"_s,
         editor + press(u"Add domain"_s) + fill(domain, u"nas.lan"_s, 2), isLong},
        {u"S23_saving"_s, u"split-dns"_s,
         editor + fill(domain, u"nas.lan"_s) + hold(u"SetLocalNetworkAccess"_s) + press(u"Save"_s)},
        {u"S24_bad-domain"_s, u"split-dns"_s, editor + fill(domain, u"not a domain"_s)},
        {u"S24_duplicate-domain"_s, u"split-dns"_s,
         editor + press(u"Add domain"_s) + fill(domain, u"home.arpa"_s, 2)},
        {u"S24_bad-server"_s, u"split-dns"_s, editor + fill(server, u"nonsense"_s)},
        {u"S24_tunnel-does-not-reach"_s, u"split-dns"_s, editor + fill(server, u"172.16.5.1"_s)},
        {u"S24_connection-open"_s, twoWays, editor + press(u"Connection"_s)},
        {u"S24_automatic"_s, twoWays, editor, isLong},
        {u"S24_local-directly"_s, twoWays, directly, isLong},
        {u"S24_rules-open"_s, twoWays, editor + press(u"Local network"_s)},
        {u"S24_no-rule-fits"_s, twoWays, directly + fill(server, u"172.16.5.1"_s), isLong},
        {u"S24_server-missing"_s, twoWays, directly + fill(server, {}), isLong},
    };
    for (const auto *state : {"CHANGING", "PORT_IN_USE", "FAILED"}) {
        const QString name = QString::fromLatin1(state);
        pictures << NetworkPicture{
            u"S22_status-"_s + name.toLower().replace(u'_', u'-'), u"split-dns"_s,
            local(u"OFF"_s, {{u"split_dns"_s, u"SPLIT_DNS_"_s + name}}) + dns};
    }
    return pictures;
}

// S25 Ping, S26 DNS check, S27 Privacy policy

QJsonObject systemDns() {
    return {{u"kind"_s, u"SYSTEM_DNS_DIRECT"_s}, {u"interface_name"_s, u"eth0"_s}};
}

// Two answers like those of a server at home, with what is different in them. Null takes something away.
Steps dnsAnswers(const QJsonObject &first, const QJsonObject &second) {
    const auto make = [](bool isIpv6, const QJsonObject &change) {
        return changed(QJsonObject{{u"outcome"_s, u"RESPONSE"_s},
                                   {u"response_code"_s, 0},
                                   {u"latency_ms"_s, isIpv6 ? 18 : 12},
                                   {u"server"_s, u"192.168.1.1"_s},
                                   {u"route"_s, systemDns()},
                                   {u"ipv6"_s, isIpv6}},
                       change);
    };
    return answerWith(u"RunDnsCheck"_s, u"DnsCheckResponse"_s,
                      {{u"answers"_s, QJsonArray{make(false, first), make(true, second)}}});
}

QList<NetworkPicture> pingPictures() {
    const auto ping = [](const QString &target) {
        return open(Route::Ping) + fill(u"IP address or hostname"_s, target) + hit(Qt::Key_Return);
    };
    const Steps done = sees(u"4 sent"_s);
    const QString inspect = u"InspectPingRoute"_s;
    const QJsonObject notFound{{u"response_code"_s, 3}, {u"server"_s, QJsonValue::Null}};
    QList<NetworkPicture> pictures{
        {u"S25_empty"_s, u"logged-in"_s, open(Route::Ping)},
        {u"S25_invalid"_s, u"logged-in"_s, ping(u"not an address"_s)},
        {u"S25_finding-route"_s, u"logged-in"_s, hold(inspect) + ping(u"192.0.2.10"_s)},
        {u"S25_running"_s, u"logged-in"_s, ping(u"10.8.0.97"_s) + sees(u"seq=2"_s)},
        {u"S25_stopped"_s, u"logged-in"_s,
         ping(u"10.8.0.97"_s) + sees(u"seq=2"_s) + press(u"Stop"_s), isLong},
        {u"S25_direct"_s, u"logged-in"_s, ping(u"192.0.2.10"_s) + done, isLong},
        {u"S25_wireguard"_s, u"tunnel-connected"_s, ping(u"10.8.0.1"_s) + done},
        {u"S25_mullvad"_s, u"connected"_s, ping(u"192.0.2.10"_s) + done, isLong},
        {u"S25_local"_s, u"rules"_s, ping(u"192.168.1.1"_s) + done, isLong},
        {u"S25_hostname"_s, u"logged-in"_s, ping(u"nas.example.net"_s) + done},
        {u"S25_hostname-split-dns"_s, u"split-dns"_s,
         [](App &app) {
             app.service.control(u"set"_s,
                                 {{u"name"_s, u"wifi"_s}, {u"value"_s, QJsonValue::Null}});
         } + ping(u"nas.home.arpa"_s) +
             done},
        {u"S25_timeout"_s, u"logged-in"_s, ping(u"10.8.0.99"_s) + done, isLong},
        {u"S25_unreachable"_s, u"logged-in"_s, ping(u"10.8.0.98"_s) + sees(u" sent"_s)},
        {u"S25_lookup-failed"_s, u"logged-in"_s,
         dnsAnswers(notFound, notFound) + ping(u"nowhere.example.net"_s) + sees(u"No ping sent"_s)},
        {u"S25_network-changed"_s, u"logged-in"_s,
         answerWith(inspect, u"ToolRouteInfo"_s,
                    {{u"kind"_s, u"DIRECT_NO_VPN"_s}, {u"interface_name"_s, u"wlan0"_s}}, 2) +
             ping(u"192.0.2.10"_s) + sees(u" sent /"_s)},
        {u"S25_other-way"_s, u"tunnel-connected"_s,
         answerWith(inspect, u"ToolRouteInfo"_s,
                    {{u"kind"_s, u"DIRECT_NO_VPN"_s}, {u"interface_name"_s, u"wlan0"_s}}, 4) +
             ping(u"10.8.0.1"_s) + sees(u" sent /"_s),
         isLong},
        {u"S25_old-service"_s, u"old-service"_s, open(Route::Ping)},
    };
    for (const auto *reason : {"KILL_SWITCH", "WAITING_FOR_MULLVAD", "WIREGUARD_OFF",
                               "WIREGUARD_UNAVAILABLE", "LOCAL_ICMP_UNSUPPORTED",
                               "MULLVAD_CONNECTING", "MULLVAD_BLOCKED", "SPLIT_DNS_UNAVAILABLE",
                               "PRIVATE_DNS", "NOT_IN_ALLOWED_IPS", "BLOCK_REASON_UNSPECIFIED"}) {
        const QString name = QString::fromLatin1(reason);
        QJsonObject route{
            {u"kind"_s, u"BLOCKED"_s}, {u"block_reason"_s, name}, {u"range"_s, u"10.8.0.0/24"_s}};
        if (name == u"SPLIT_DNS_UNAVAILABLE")
            route[u"suffix"_s] = u"home.arpa"_s;
        pictures << NetworkPicture{u"S25_blocked-"_s + name.toLower().replace(u'_', u'-'),
                                   u"logged-in"_s,
                                   answerWith(inspect, u"ToolRouteInfo"_s, route, 9) +
                                       ping(u"10.8.0.1"_s) + sees(u"0 sent"_s)};
    }
    return pictures;
}

QList<NetworkPicture> dnsCheckPictures() {
    const auto check = [](const QString &name) {
        return open(Route::DnsCheck) + fill(u"Domain name"_s, name) + hit(Qt::Key_Return);
    };
    const Steps example = check(u"example.net"_s) + sees(u"Answers"_s);
    const QJsonObject blockedRoute{{u"kind"_s, u"BLOCKED"_s},
                                   {u"block_reason"_s, u"SPLIT_DNS_UNAVAILABLE"_s},
                                   {u"suffix"_s, u"home.arpa"_s}};
    const QJsonObject noDns{{u"outcome"_s, u"BLOCKED"_s},
                            {u"response_code"_s, QJsonValue::Null},
                            {u"server"_s, QJsonValue::Null},
                            {u"route"_s, blockedRoute}};
    const QJsonObject timeout{{u"outcome"_s, u"TIMEOUT"_s}, {u"response_code"_s, QJsonValue::Null}};
    const auto addresses = [](const QStringList &all) {
        return QJsonObject{{u"addresses"_s, QJsonArray::fromStringList(all)}};
    };
    QList<NetworkPicture> pictures{
        {u"S26_empty"_s, u"logged-in"_s, open(Route::DnsCheck)},
        {u"S26_invalid"_s, u"logged-in"_s, check(u"not a domain"_s)},
        {u"S26_finding-route"_s, u"logged-in"_s, hold(u"RunDnsCheck"_s) + check(u"example.net"_s)},
        {u"S26_direct"_s, u"logged-in"_s, example, isLong},
        {u"S26_mullvad"_s, u"connected"_s, example, isLong},
        {u"S26_split-dns"_s, u"split-dns"_s, check(u"nas.home.arpa"_s) + sees(u"Answers"_s),
         isLong},
        {u"S26_many-addresses"_s, u"logged-in"_s,
         dnsAnswers(addresses({u"192.0.2.10"_s, u"192.0.2.11"_s, u"192.0.2.12"_s}),
                    addresses({u"2001:db8::10"_s, u"2001:db8:1234:5678:9abc:def0:1234:5678"_s})) +
             example,
         isLong},
        {u"S26_timeout"_s, u"logged-in"_s, dnsAnswers(timeout, timeout) + example, isLong},
        {u"S26_blocked"_s, u"split-dns"_s,
         dnsAnswers(noDns, noDns) + check(u"nas.home.arpa"_s) + sees(u"Answers"_s), isLong},
        {u"S26_two-routes"_s, u"logged-in"_s,
         dnsAnswers(addresses({u"192.0.2.10"_s}), noDns) + example, isLong},
        {u"S26_failed"_s, u"logged-in"_s, fail(u"RunDnsCheck"_s) + example},
        {u"S26_old-service"_s, u"old-service"_s, open(Route::DnsCheck)},
    };
    const QList<std::pair<QString, int>> codes{
        {u"nxdomain"_s, 3}, {u"servfail"_s, 2}, {u"refused"_s, 5}, {u"other-code"_s, 9}};
    for (const auto &[name, code] : codes) {
        const QJsonObject refusal{{u"response_code"_s, code}};
        pictures << NetworkPicture{u"S26_"_s + name, u"logged-in"_s,
                                   dnsAnswers(refusal, refusal) + example, isLong};
    }
    return pictures;
}

QList<NetworkPicture> policyPictures() {
    return {{u"S27_default"_s, u"logged-in"_s, open(Route::PrivacyPolicy), isLong}};
}

} // namespace

PingForPictures::PingForPictures() {
    QFile file(program());
    if (!file.open(QIODevice::WriteOnly))
        qFatal("The stand-in for ping can't be written");
    file.write(R"(#!/bin/bash
address=${!#}
n=$(($(cat "$0.count" 2>/dev/null || echo 0) + 1))
echo $n >"$0.count"
case $address in
    *.99) echo '1 packets transmitted, 0 received, 100% packet loss, time 0ms'; exit 1 ;;
    *.98) echo 'From 10.8.0.1 icmp_seq=1 Destination Host Unreachable'
        echo '1 packets transmitted, 0 received, +1 errors, 100% packet loss, time 0ms'; exit 1 ;;
    *.97) [[ $n -le 2 ]] || exec sleep 60 ;;
esac
times=(11.8 12.4 12.1 14.0)
echo "64 bytes from $address: icmp_seq=1 ttl=64 time=${times[$(((n - 1) % 4))]} ms"
)");
    file.setPermissions(QFile::ReadOwner | QFile::WriteOwner | QFile::ExeOwner);
}

const QList<NetworkPicture> &networkPictures() {
    static const auto pictures = importPictures() + tunnelPictures() + rangesPictures() +
                                 autoSwitchPictures() + localNetworkPictures() + rulePictures() +
                                 splitDnsPictures() + pingPictures() + dnsCheckPictures() +
                                 policyPictures() + QList{serviceDoesNotAnswer()};
    return pictures;
}

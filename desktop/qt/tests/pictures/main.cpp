// SPDX-License-Identifier: GPL-3.0-or-later
// Pictures of the real window for the eye, each of a scene of the fake service, and next to each a file with
// the place and look of everything in it. See DEVELOPMENT.md.
#include "account-pictures.h"
#include "app-for-tests.h"
#include "desktop-pictures.h"
#include "location-pictures.h"
#include "measure.h"
#include "network-pictures.h"
#include "settings-pictures.h"

#include <QCommandLineParser>
#include <QDir>
#include <QFile>
#include <QJsonDocument>
#include <QTimeZone>

using namespace Qt::StringLiterals;

namespace {

// A page is reached the way a user gets there: by pressing what these names belong to.
struct Picture {
    QString name;
    QString scene;
    QStringList presses{};
};

const QList<Picture> pictures{
    {u"main-first-start"_s, u"first-start"_s},
    {u"main-logged-out-tunnel-off"_s, u"logged-out-with-tunnel"_s},
    {u"main-logged-out-tunnel-connected"_s, u"logged-out-tunnel-connected"_s},
    {u"main-logged-in"_s, u"tunnel-saved"_s},
    {u"main-connecting"_s, u"connecting"_s},
    {u"main-both-connecting"_s, u"both-connecting"_s},
    {u"main-connected"_s, u"connected"_s},
    {u"main-both-connected"_s, u"both-connected"_s},
    {u"main-tunnel-connected"_s, u"tunnel-connected"_s},
    {u"main-paused"_s, u"tunnel-paused"_s},
    {u"main-waiting-for-network"_s, u"tunnel-without-network"_s},
    {u"main-waiting-for-mullvad"_s, u"tunnel-waits-for-mullvad"_s},
    {u"main-blocked"_s, u"blocked-with-tunnel"_s},
    {u"main-blocked-no-tunnel"_s, u"blocked"_s},
    {u"main-blocked-firewall"_s, u"blocked-by-firewall"_s},
    {u"main-offline"_s, u"offline"_s},
    {u"main-not-blocked"_s, u"not-blocked"_s},
    {u"main-disconnecting"_s, u"disconnecting"_s},
    {u"main-tunnel-failed"_s, u"tunnel-failed"_s},
    {u"main-out-of-time"_s, u"out-of-time-with-tunnel"_s},
    {u"main-out-of-time-blocked"_s, u"out-of-time-blocked"_s},
    {u"main-device-removed"_s, u"removed-device-with-tunnel"_s},
    {u"main-device-removed-blocked"_s, u"removed-device-blocked"_s},
    {u"main-locked-down"_s, u"locked-down"_s},
    {u"main-logged-out-locked-down"_s, u"logged-out-locked-down"_s},
    {u"main-logged-out-locked-down-tunnel"_s, u"logged-out-locked-down-with-tunnel"_s},
    {u"main-logged-out-blocked"_s, u"logged-out-blocked"_s},
    {u"main-unprotected"_s, u"unprotected"_s},
    {u"main-logged-out-unprotected"_s, u"logged-out-locked-down-unprotected"_s},
    {u"main-nothing-blocked"_s, u"blocked-without-firewall"_s},
    {u"main-nothing-blocked-connected"_s, u"connected-without-firewall"_s},
    {u"main-close-to-expiry"_s, u"close-to-expiry"_s},
    {u"main-update"_s, u"upgrade-available"_s},
    {u"main-beta"_s, u"beta-available"_s},
    {u"main-unsupported"_s, u"unsupported-version"_s},
    {u"main-long-names"_s, u"long-names"_s},
    {u"dialog-unblock"_s, u"removed-device-blocked"_s, {u"Log in"_s}},
    {u"dialog-troubleshoot"_s, u"not-blocked"_s, {u"Troubleshoot"_s}},
    {u"dialog-troubleshoot-firewall"_s, u"blocked-by-firewall"_s, {u"Troubleshoot"_s}},
    {u"features"_s, u"connected-with-all-features"_s, {u"Active features"_s}},
    {u"features-none"_s, u"connected-without-features"_s, {u"Active features"_s}},
    {u"details"_s, u"connected-with-features"_s, {u"Connection details"_s}},
    {u"details-connecting"_s, u"connecting"_s, {u"Connection details"_s}},
};

const QList<QSize> sizes{{800, 640}, {640, 480}};

// Every run is at this moment, as the pictures of the Electron app are.
const QDateTime now(QDate(2026, 12, 28), QTime(12, 0), QTimeZone::UTC);

QString baseName(const QString &name, const QSize &size) {
    return u"%1_%2x%3"_s.arg(name).arg(size.width()).arg(size.height());
}

// Answers of the service can still be on their way.
void waitUntilStill(QQuickWindow &window) {
    QJsonObject last;
    for (int same = 0; same < 5; ++same) {
        QTest::qWait(50);
        const auto next = measure(window);
        if (next != last)
            same = 0;
        last = next;
    }
}

// Those whose name starts with `only`.
bool isWanted(const QString &name, const QString &only) {
    return name.startsWith(only);
}

void save(AppForTests &app, const QDir &folder, const QString &name, const QSize &size) {
    app.resize(size);
    // The mouse of the desktop may be somewhere on the page.
    QEvent leave(QEvent::Leave);
    QCoreApplication::sendEvent(&app.window, &leave);
    waitUntilStill(app.window);
    const QString base = folder.filePath(baseName(name, size));
    const QByteArray measurements = QJsonDocument(measure(app.window)).toJson();
    QFile file(base + ".json"_L1);
    if (!app.window.grabWindow().save(base + ".png"_L1) || !file.open(QIODevice::WriteOnly) ||
        file.write(measurements) != measurements.size())
        qFatal("%ls can't be saved", qUtf16Printable(name));
}

// The state while the service is away has no scene.
void takeLaunchPictures(const QDir &folder, const QString &only) {
    const std::pair<QString, QString> states[]{{u"active"_s, u"launch"_s},
                                               {u"inactive"_s, u"launch-service-off"_s},
                                               {u"failed"_s, u"launch-service-fails"_s}};
    for (const auto &[state, name] : states) {
        const QString dialog = state == u"active" ? u"dialog-launch"_s : name;
        if (!isWanted(name, only) && !isWanted(dialog, only))
            continue;
        AppForTests app({.startService = false,
                         .serviceCommand = {u"echo"_s, u"ActiveState="_s + state},
                         .now = now});
        QTest::qWait(300);
        if (isWanted(name, only)) {
            for (const auto &size : sizes)
                save(app, folder, name, size);
        }
        if (dialog != name && isWanted(dialog, only)) {
            app.click(u"Learn more"_s);
            for (const auto &size : sizes)
                save(app, folder, dialog, size);
        }
    }
}

QHash<QString, qreal> readScrolls(const QString &path) {
    QHash<QString, qreal> scrolls;
    QFile file(path);
    if (path.isEmpty())
        return scrolls;
    if (!file.open(QIODevice::ReadOnly))
        qFatal("%ls can't be read", qUtf16Printable(path));
    for (const QByteArray &line : file.readAll().split('\n')) {
        const auto parts = line.split('\t');
        if (parts.size() == 2)
            scrolls.insert(QString::fromUtf8(parts[0]), parts[1].toDouble());
    }
    return scrolls;
}

// Each size is a run of its own, because what is in the middle of the page depends on the way there.
// `scrolls` says how much further to scroll to be where the other picture is.
void take(const NetworkPicture &picture, const QDir &folder, const QHash<QString, qreal> &scrolls) {
    const auto saveThere = [&](NetworkApp &app, const QString &name, const QSize &size) {
        if (const qreal further = scrolls.value(baseName(name, size)); further != 0)
            app.scroll(app.scrolled() + further);
        save(app, folder, name, size);
    };
    for (const auto &size : sizes) {
        const PingForPictures ping;
        NetworkApp app({.scene = picture.scene, .now = now, .pingProgram = ping.program()});
        app.resize(size);
        picture.steps(app);
        saveThere(app, picture.name, size);
        for (int part = 2; picture.isLong && part <= 6 && app.scrollOn(); ++part)
            saveThere(app, u"%1-part%2"_s.arg(picture.name).arg(part), size);
    }
    QTextStream(stdout) << picture.name << Qt::endl;
}

} // namespace

int main(int argc, char **argv) {
    const QGuiApplication application(argc, argv);
    QCommandLineParser options;
    options.addPositionalArgument(u"folder"_s, u"Where to save them"_s);
    options.addOption({u"only"_s, u"Only those that start with this"_s, u"name"_s});
    options.addOption({u"scrolls"_s,
                       u"How much further to scroll, as lines of name, tab and pixels"_s,
                       u"file"_s});
    options.process(application);
    const QDir folder(options.positionalArguments().value(0));
    const QString only = options.value(u"only"_s);
    const auto scrolls = readScrolls(options.value(u"scrolls"_s));

    for (const auto &picture : pictures) {
        if (!isWanted(picture.name, only))
            continue;
        AppForTests app({.scene = picture.scene, .now = now});
        for (const auto &name : picture.presses) {
            app.click(name);
            QTest::qWait(300);
        }
        for (const auto &size : sizes)
            save(app, folder, picture.name, size);
        QTextStream(stdout) << picture.name << Qt::endl;
    }
    for (const auto &picture : networkPictures()) {
        if (isWanted(picture.name, only))
            take(picture, folder, scrolls);
    }
    const AppsForTests apps;
    for (const auto &picture :
         accountPictures() + settingsPictures() + desktopPictures(apps) + locationPictures()) {
        if (!isWanted(picture.name, only))
            continue;
        AppForTests app({.scene = picture.scene,
                         .now = now,
                         .loginResultTime = std::chrono::hours(1),
                         .apiReachableTime = std::chrono::hours(1),
                         .preferences = picture.preferences,
                         .version = picture.version,
                         .changes = picture.changes});
        picture.steps(app);
        for (const auto &size : sizes) {
            app.resize(size);
            picture.atEachSize(app);
            save(app, folder, picture.name, size);
        }
        QTextStream(stdout) << picture.name << Qt::endl;
    }
    takeLaunchPictures(folder, only);
    return 0;
}

// SPDX-License-Identifier: GPL-3.0-or-later
#include "preferences.h"

#include <QDir>
#include <QJsonArray>
#include <QJsonDocument>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTest>

using namespace Qt::StringLiterals;
using krtek::opensWindowAtStart;
using krtek::Preferences;
using krtek::PreferenceValues;

class PreferencesTest : public QObject {
    Q_OBJECT

private slots:
    void init() {
        m_folder.emplace();
        QVERIFY(m_folder->isValid());
    }

    void saysWhetherTheWindowOpensAtStart() {
        PreferenceValues values;
        QVERIFY(opensWindowAtStart(values));
        values.startMinimized = true;
        QVERIFY(!opensWindowAtStart(values));
        values = {};
        values.unpinnedWindow = false;
        QVERIFY(!opensWindowAtStart(values));
    }

    void createsAFileWithTheDefaults() {
        const Preferences preferences(path());
        QCOMPARE(preferences.values(), PreferenceValues());
        QCOMPARE(read(path()),
                 QByteArray(R"({"animateMap":true,"autoConnect":false,)"
                            R"("browsedForSplitTunnelingApplications":[],)"
                            R"("changelogDisplayedForVersion":"","enableSystemNotifications":true,)"
                            R"("monochromaticIcon":false,"preferredLocale":"system",)"
                            R"("startMinimized":false,"unpinnedWindow":true,)"
                            R"("updateDismissedForVersion":""})"));
    }

    void readsTheFileOfTheElectronApp() {
        write(R"({"preferredLocale":"pl","autoConnect":true,"enableSystemNotifications":false,)"
              R"("monochromaticIcon":true,"startMinimized":true,"unpinnedWindow":false,)"
              R"("browsedForSplitTunnelingApplications":["/a","/b"],)"
              R"("changelogDisplayedForVersion":"2026.1","updateDismissedForVersion":"2026.2",)"
              R"("animateMap":false})");
        const Preferences preferences(path());
        const PreferenceValues expected{
            .preferredLocale = u"pl"_s,
            .autoConnect = true,
            .enableSystemNotifications = false,
            .monochromaticIcon = true,
            .startMinimized = true,
            .unpinnedWindow = false,
            .browsedForSplitTunnelingApplications = {u"/a"_s, u"/b"_s},
            .changelogDisplayedForVersion = u"2026.1"_s,
            .updateDismissedForVersion = u"2026.2"_s,
            .animateMap = false,
        };
        QCOMPARE(preferences.values(), expected);
    }

    void missingKeysGetTheDefaultAndUnknownOnesStay() {
        write(R"({"autoConnect":true,"later":{"a":[1]}})");
        Preferences preferences(path());
        QVERIFY(preferences.values().autoConnect);
        QVERIFY(preferences.values().enableSystemNotifications);

        preferences.change([](auto &values) { values.startMinimized = true; });
        const auto contents = QJsonDocument::fromJson(read(path())).object();
        QCOMPARE(contents.value(u"later").toObject().value(u"a").toArray().size(), 1);
        QCOMPARE(contents.value(u"startMinimized"), QJsonValue(true));
        QCOMPARE(contents.value(u"autoConnect"), QJsonValue(true));
    }

    void savesEveryChange() {
        Preferences preferences(path());
        QSignalSpy changes(&preferences, &Preferences::changed);
        preferences.change([](auto &values) { values.preferredLocale = u"de"_s; });
        QCOMPARE(changes.count(), 1);
        QCOMPARE(Preferences(path()).values().preferredLocale, u"de"_s);
        preferences.change([](auto &values) { values.preferredLocale = u"de"_s; });
        QCOMPARE(changes.count(), 1);
    }

    void keepsAFileThatItCantUse_data() {
        QTest::addColumn<QByteArray>("contents");
        QTest::newRow("empty") << QByteArray();
        QTest::newRow("cut off") << QByteArray(R"({"autoConnect":tr)");
        QTest::newRow("no object") << QByteArray("[]");
        QTest::newRow("wrong type") << QByteArray(R"({"autoConnect":"yes","startMinimized":true})");
        QTest::newRow("null") << QByteArray(R"({"preferredLocale":null})");
        QTest::newRow("wrong list")
            << QByteArray(R"({"browsedForSplitTunnelingApplications":["/a",1]})");
    }

    void keepsAFileThatItCantUse() {
        QFETCH(QByteArray, contents);
        write(contents);
        Preferences preferences(path());
        QCOMPARE(preferences.values(), PreferenceValues());
        QCOMPARE(read(path()), contents);
        QCOMPARE(files(), QStringList{u"gui_settings.json"_s});

        preferences.change([](auto &values) { values.monochromaticIcon = true; });
        QCOMPARE(read(m_folder->filePath(u"gui_settings.unusable.json"_s)), contents);
        PreferenceValues expected;
        expected.monochromaticIcon = true;
        QCOMPARE(Preferences(path()).values(), expected);

        // Once is enough, and an older one is not replaced.
        preferences.change([](auto &values) { values.monochromaticIcon = false; });
        QCOMPARE(files().size(), 2);
        write("{");
        Preferences(path()).change([](auto &values) { values.autoConnect = true; });
        QCOMPARE(read(m_folder->filePath(u"gui_settings.unusable.json"_s)), contents);
        QCOMPARE(read(m_folder->filePath(u"gui_settings.unusable-2.json"_s)), QByteArray("{"));
    }

    void isInTheFolderOfTheElectronApp() {
        QCOMPARE(krtek::preferencesFolder(), qEnvironmentVariable("XDG_CONFIG_HOME") + u"/Krtek"_s);
    }

private:
    QString path() const { return m_folder->filePath(u"gui_settings.json"_s); }
    QStringList files() const { return QDir(m_folder->path()).entryList(QDir::Files); }

    void write(const QByteArray &contents) const {
        QFile file(path());
        QVERIFY(file.open(QIODevice::WriteOnly));
        file.write(contents);
    }

    static QByteArray read(const QString &path) {
        QFile file(path);
        return file.open(QIODevice::ReadOnly) ? file.readAll() : QByteArray("no file");
    }

    std::optional<QTemporaryDir> m_folder;
};

QTEST_GUILESS_MAIN(PreferencesTest)
#include "tst_preferences.moc"

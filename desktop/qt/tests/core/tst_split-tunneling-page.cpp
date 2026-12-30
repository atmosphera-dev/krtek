// SPDX-License-Identifier: GPL-3.0-or-later
#include "desktop/split-tunneling-page.h"

#include <QTest>

using namespace Qt::StringLiterals;
using namespace krtek;
using namespace krtek::desktop;

namespace {

App app(const QString &name, AppWarning warning = AppWarning::None) {
    return {.path = u"/apps/%1.desktop"_s.arg(name),
            .name = name,
            .iconPath = u"/icons/%1#%.svg"_s.arg(name),
            .command = QStringList{name},
            .warning = warning};
}

QStringList namesOf(const QList<AppRow> &rows) {
    QStringList names;
    for (const auto &row : rows)
        names << row.name;
    return names;
}

} // namespace

class SplitTunnelingPageTest : public QObject {
    Q_OBJECT

    const Catalog m_catalog;
    const QList<App> m_apps{app(u"Files"_s), app(u"Firefox"_s, AppWarning::MayRunAlready),
                            app(u"Terminal"_s, AppWarning::StartsElsewhere)};

private slots:
    void showsTheApps() {
        const SplitTunnelingState state{.apps = m_apps};
        const auto rows = appRows(state);
        QCOMPARE(namesOf(rows), (QStringList{u"Files"_s, u"Firefox"_s, u"Terminal"_s}));
        QVERIFY(!rows[0].hasWarning && !rows[0].isDimmed);
        QVERIFY(rows[1].hasWarning && !rows[1].isDimmed);
        QVERIFY(rows[2].hasWarning && rows[2].isDimmed);
        QCOMPARE(rows[0].key, m_apps[0].path);
        QCOMPARE(rows[0].picture, QUrl(u"file:///icons/Files%23%25.svg"_s));
        QVERIFY(appRows({.apps = QList{App{.name = u"Plain"_s}}}).first().picture.isEmpty());
        const auto page = splitTunnelingPage(state, m_catalog);
        QVERIFY(page.isSupported && !page.isReading && page.notFound.isEmpty());
    }

    void searchesInTheNames() {
        SplitTunnelingState state{.apps = m_apps, .search = u"FI"_s};
        QCOMPARE(namesOf(appRows(state)), (QStringList{u"Files"_s, u"Firefox"_s}));
        QCOMPARE(splitTunnelingPage(state, m_catalog).notFound, QString());
        state.search = u"<i>x"_s;
        QVERIFY(appRows(state).isEmpty());
        const auto page = splitTunnelingPage(state, m_catalog);
        // What the user types is never markup.
        QCOMPARE(page.notFound, u"No result for <b>&lt;i&gt;x</b>."_s);
        QVERIFY(!page.isReading);
    }

    void saysThatItReads() {
        const auto page = splitTunnelingPage({}, m_catalog);
        QVERIFY(page.isReading);
        QVERIFY(page.notFound.isEmpty());
        // Whether there is one with this name is not known yet.
        const auto searching = splitTunnelingPage({.search = u"x"_s}, m_catalog);
        QVERIFY(searching.isReading);
        QVERIFY(searching.notFound.isEmpty());
    }

    void stopsReadingWhenThereAreNoApps() {
        const auto page = splitTunnelingPage({.apps = QList<App>()}, m_catalog);
        QVERIFY(!page.isReading);
        QVERIFY(page.notFound.isEmpty());
        QVERIFY(!splitTunnelingPage({.apps = QList<App>(), .search = u"x"_s}, m_catalog)
                     .notFound.isEmpty());
    }

    void showsTheAppsAlsoWhenTheyCanNotBeExcluded() {
        const SplitTunnelingState state{.apps = m_apps, .isSupported = false};
        for (const auto &row : appRows(state))
            QVERIFY(row.isDimmed);
        const auto page = splitTunnelingPage(state, m_catalog);
        QVERIFY(!page.isSupported);
        QCOMPARE(page.unsupportedText, u"Split tunneling is not supported by your system."_s);
    }

    void warnsBeforeAnAppStarts() {
        using enum AppNotice;
        QCOMPARE(noticeBefore(m_apps[0], true), None);
        QCOMPARE(noticeBefore(m_apps[1], true), MayRunAlready);
        QCOMPARE(noticeBefore(m_apps[2], true), CanNotBeExcluded);
        for (const auto &each : m_apps)
            QCOMPARE(noticeBefore(each, false), NotSupported);
    }

    void saysWhatIsWrong() {
        using enum AppNotice;
        const auto text = [this](AppNotice notice) {
            return appDialog(notice, u"Firefox"_s, m_catalog).text;
        };
        QCOMPARE(text(MayRunAlready),
                 u"If it\u2019s already running, close Firefox before launching it from here. "
                 "Otherwise it might not be excluded from the VPN tunnel."_s);
        QCOMPARE(text(CanNotBeExcluded),
                 u"Firefox is problematic and can\u2019t be excluded from the VPN tunnel."_s);
        QCOMPARE(text(NotSupported), u"To use Split tunneling, please change to a Linux kernel "
                                     "version that supports cgroup v1."_s);
        QCOMPARE(text(NotStarted), u"Unable to launch selection. Please try again or send a "
                                   "problem report."_s);
        QCOMPARE(text(NoCommand), u"Unable to launch selection. Please send a problem report."_s);
        QCOMPARE(text(None), QString());
        const auto close = [this](AppNotice notice) {
            return appDialog(notice, {}, m_catalog).closeText;
        };
        QCOMPARE(close(MayRunAlready), u"Cancel"_s);
        QCOMPARE(close(CanNotBeExcluded), u"Back"_s);
        QCOMPARE(close(NotSupported), u"Got it!"_s);
        QCOMPARE(close(NotStarted), u"Close"_s);
        QCOMPARE(close(NoCommand), u"Close"_s);
    }

    void offersToStartOnlyWhatCanBeExcluded() {
        using enum AppNotice;
        for (const auto notice :
             {MayRunAlready, CanNotBeExcluded, NotSupported, NotStarted, NoCommand}) {
            const auto dialog = appDialog(notice, {}, m_catalog);
            const bool isFailure = notice == NotStarted || notice == NoCommand;
            QCOMPARE(dialog.offersStart, notice == MayRunAlready);
            QCOMPARE(dialog.isInformation, notice == NotSupported);
            QCOMPARE(dialog.isProblem, isFailure || notice == CanNotBeExcluded);
            QCOMPARE(dialog.iconName, isFailure ? u"icon-alert-circle"_s : u"icon-info-circle"_s);
        }
    }
};

QTEST_GUILESS_MAIN(SplitTunnelingPageTest)
#include "tst_split-tunneling-page.moc"

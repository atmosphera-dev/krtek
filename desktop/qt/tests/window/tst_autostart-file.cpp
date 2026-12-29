// SPDX-License-Identifier: GPL-3.0-or-later
#include "autostart-file.h"

#include <QDir>
#include <QSignalSpy>
#include <QStandardPaths>
#include <QTemporaryDir>
#include <QTest>

using namespace Qt::StringLiterals;
using krtek::app::AutostartFile;

class AutostartFileTest : public QObject {
    Q_OBJECT

private slots:
    void init() {
        m_folder.emplace();
        QDir().mkpath(m_folder->filePath(u"config"_s));
        qputenv("XDG_CONFIG_HOME", QFile::encodeName(m_folder->filePath(u"config"_s)));
        qputenv("XDG_DATA_DIRS", QFile::encodeName(m_folder->filePath(u"share"_s)));
    }

    void linksToTheInstalledApp() {
        installApp();
        AutostartFile autostart;
        QSignalSpy changed(&autostart, &AutostartFile::changed);
        // That there is no file is what most people have, so nothing is said about it.
        QTest::failOnWarning();
        QVERIFY(!autostart.isOn());
        autostart.setOn(false);
        QVERIFY(changed.isEmpty());

        autostart.setOn(true);
        QVERIFY(autostart.isOn());
        QCOMPARE(changed.size(), 1);
        QCOMPARE(QFile::symLinkTarget(link()), app());
        QVERIFY(AutostartFile().isOn());
        autostart.setOn(true);
        QCOMPARE(changed.size(), 1);

        autostart.setOn(false);
        QVERIFY(!autostart.isOn());
        QVERIFY(!QFileInfo(link()).isSymLink());
        QVERIFY(QFile::exists(app()));
        QCOMPARE(changed.size(), 2);
    }

    void replacesALinkThatLeadsNowhere() {
        installApp();
        QVERIFY(QDir().mkpath(QFileInfo(link()).path()));
        QVERIFY(QFile::link(u"/opt/gone.desktop"_s, link()));
        AutostartFile autostart;
        QVERIFY(!autostart.isOn());
        autostart.setOn(true);
        QCOMPARE(QFile::symLinkTarget(link()), app());
    }

    void staysOffWithoutAnInstalledApp() {
        AutostartFile autostart;
        QSignalSpy changed(&autostart, &AutostartFile::changed);
        QTest::ignoreMessage(QtWarningMsg, "There is no io.github.alexindigo.krtek.desktop");
        QTest::ignoreMessage(QtWarningMsg, "The start with the system could not be turned on");
        autostart.setOn(true);
        QVERIFY(!autostart.isOn());
        QVERIFY(changed.isEmpty());
    }

private:
    QString link() const {
        return m_folder->filePath(u"config/autostart/io.github.alexindigo.krtek.desktop"_s);
    }
    QString app() const {
        return m_folder->filePath(u"share/applications/io.github.alexindigo.krtek.desktop"_s);
    }
    void installApp() const {
        QVERIFY(QDir().mkpath(QFileInfo(app()).path()));
        QFile file(app());
        QVERIFY(file.open(QFile::WriteOnly));
    }

    std::optional<QTemporaryDir> m_folder;
};

QTEST_GUILESS_MAIN(AutostartFileTest)
#include "tst_autostart-file.moc"

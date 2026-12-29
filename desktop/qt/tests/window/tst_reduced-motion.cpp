// SPDX-License-Identifier: GPL-3.0-or-later
#include "reduced-motion.h"

#include <QDBusMetaType>
#include <QSignalSpy>
#include <QTest>

using namespace Qt::StringLiterals;
using namespace krtek::app;

// A portal with the settings of a desktop.
class Portal : public QObject {
    Q_OBJECT
    Q_CLASSINFO("D-Bus Interface", "org.freedesktop.portal.Settings")

public:
    PortalSettings settings;

public slots:
    Q_SCRIPTABLE krtek::app::PortalSettings ReadAll(const QStringList &spaces) {
        ++questions;
        PortalSettings answer;
        for (const auto &space : spaces)
            answer[space] = settings.value(space);
        return answer;
    }

signals:
    Q_SCRIPTABLE void SettingChanged(const QString &space, const QString &key,
                                     const QDBusVariant &value);

public:
    int questions = 0;
};

class ReducedMotionTest : public QObject {
    Q_OBJECT

private slots:
    void initTestCase() { qDBusRegisterMetaType<PortalSettings>(); }

    void followsBothSettings_data() {
        QTest::addColumn<QVariantMap>("appearance");
        QTest::addColumn<QVariantMap>("gnome");
        QTest::addColumn<bool>("reduced");
        const auto motion = u"reduced-motion"_s;
        const auto animations = u"enable-animations"_s;
        QTest::newRow("neither") << QVariantMap{} << QVariantMap{} << false;
        QTest::newRow("no preference")
            << QVariantMap{{motion, 0U}} << QVariantMap{{animations, true}} << false;
        QTest::newRow("reduced") << QVariantMap{{motion, 1U}} << QVariantMap{} << true;
        QTest::newRow("no animations")
            << QVariantMap{{motion, 0U}} << QVariantMap{{animations, false}} << true;
    }
    void followsBothSettings() {
        QFETCH(QVariantMap, appearance);
        QFETCH(QVariantMap, gnome);
        QTEST(asksForReducedMotion({{u"org.freedesktop.appearance"_s, appearance},
                                    {u"org.gnome.desktop.interface"_s, gnome}}),
              "reduced");
    }

    void isOffWithoutAPortal() {
        const ReducedMotion motion(QDBusConnection::sessionBus());
        const QSignalSpy changed(&motion, &ReducedMotion::changed);
        QTRY_VERIFY(motion.children().isEmpty());
        QVERIFY(!motion.isReduced());
        QVERIFY(changed.isEmpty());
    }

    void asksThePortalAndListens() {
        const auto space = u"org.freedesktop.appearance"_s;
        const auto key = u"reduced-motion"_s;
        Portal portal;
        portal.settings[space][key] = 1U;
        auto bus = QDBusConnection::connectToBus(QDBusConnection::SessionBus, u"portal"_s);
        QVERIFY(bus.registerObject(u"/org/freedesktop/portal/desktop"_s, &portal,
                                   QDBusConnection::ExportScriptableContents));
        QVERIFY(bus.registerService(u"org.freedesktop.portal.Desktop"_s));

        const ReducedMotion motion(QDBusConnection::sessionBus());
        QTRY_VERIFY(motion.isReduced());
        QCOMPARE(portal.questions, 1);
        emit portal.SettingChanged(space, key, QDBusVariant(0U));
        QTRY_VERIFY(!motion.isReduced());
        QDBusConnection::disconnectFromBus(u"portal"_s);
    }
};

QTEST_MAIN(ReducedMotionTest)
#include "tst_reduced-motion.moc"

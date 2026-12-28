// SPDX-License-Identifier: GPL-3.0-or-later
// The bytes of a name. From test/unit/private-networks/wifi-name.spec.ts.
#include "private-networks/wifi-name.h"

#include <QTest>

using namespace Qt::StringLiterals;
using namespace krtek::networks;

class WifiNameTest : public QObject {
    Q_OBJECT

private slots:
    void keepsTheExactBytes() {
        const QByteArray bytes("\0\xff\x41\x20", 4);
        QCOMPARE(wifiNameFromBytes(bytes), u"00ff4120"_s);
        QCOMPARE(wifiNameBytes(u"00ff4120"_s), bytes);
        QCOMPARE(wifiNameFromHex(u"00FF4120"_s), u"00ff4120"_s);
    }

    void showsTextAsTextAndAnythingElseAsHex() {
        const auto text = [](const QByteArray &bytes) {
            return wifiNameText(*wifiNameFromBytes(bytes));
        };
        QCOMPARE(text("\xc5\x81\xe8\x88\xb9 "), QString::fromUtf8("\xc5\x81\xe8\x88\xb9 "));
        QCOMPARE(text(QByteArray("\0\xff\x41\x20", 4)), u"00ff4120"_s);
        // What could mislead is replaced.
        QCOMPARE(text(QByteArray("a\n\xe2\x80\xae"
                                 "b\0",
                                 7)),
                 u"a\ufffd\ufffdb\ufffd"_s);
        QCOMPARE(text("\xef\xbb\xbf"
                      "A"),
                 u"\ufeffA"_s);
    }

    void refusesNamesThatAreTooShortOrTooLong() {
        QVERIFY(!wifiNameFromBytes({}));
        QVERIFY(!wifiNameFromBytes(QByteArray(33, 'a')));
        QCOMPARE(wifiNameFromBytes(QByteArray(32, 'a'))->size(), 64);
        for (const QString &hex :
             {QString(), u"f"_s, u"xyz"_s, u"4g"_s, u"41 42"_s, u"00"_s.repeated(33)})
            QVERIFY2(!wifiNameFromHex(hex), qPrintable(hex));
    }
};

QTEST_APPLESS_MAIN(WifiNameTest)
#include "tst_wifi-name.moc"

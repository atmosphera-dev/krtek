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
        // All characters that change the direction: U+061C, U+200E and F, U+202A to E, U+2066 to 9.
        for (const QChar character : u"\u061c\u200e\u200f\u202a\u202b\u202c\u202d\u202e"
                                     u"\u2066\u2067\u2068\u2069"_s)
            QCOMPARE(text(QString(character).toUtf8()), u"\ufffd"_s);
        QCOMPARE(text("\xef\xbb\xbf"
                      "A"),
                 u"\ufeffA"_s);
    }

    void takesTypedTextExactly() {
        QCOMPARE(wifiNameFromText(u"A "_s), u"4120"_s);
        QVERIFY(!wifiNameFromText({}));
        QVERIFY(!wifiNameFromText(u"\u8239"_s.repeated(11)));
        const QString misleading = u"a\n\u202eb"_s + QChar(u'\0');
        QCOMPARE(wifiNameExactText(*wifiNameFromText(misleading)), misleading);
        QCOMPARE(wifiNameExactText(u"efbbbf41"_s), u"\ufeffA"_s);
        QVERIFY(!wifiNameExactText(u"00ff4120"_s));
        QVERIFY(wifiNameFromText(u"\U0001f600"_s));
        // Half a character can't be encoded.
        QVERIFY(!wifiNameFromText(u"a"_s + QChar(0xd800)));
        QVERIFY(!wifiNameFromText(QChar(0xd800) + u"a"_s));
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

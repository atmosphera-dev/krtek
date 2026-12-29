// SPDX-License-Identifier: GPL-3.0-or-later
// The cases of support-issue.spec.ts, which are the ones of SupportIssueUseCaseTest.kt.
#include "desktop/support-issue.h"

#include <QTest>
#include <QUrlQuery>

using namespace Qt::StringLiterals;
using namespace krtek::desktop;

namespace {

const QString details = u"App version: 2026.12-dev-abcdef\nPlatform: linux"_s;

SupportIssue issue(const QString &message, const QString &title = u"Report a problem"_s) {
    return supportIssue(title, message, u"2026.12-dev-abcdef"_s);
}

QString valueOf(const SupportIssue &issue, const QString &name) {
    return QUrlQuery(*issue.filledIn).queryItemValue(name, QUrl::FullyDecoded);
}

} // namespace

class SupportIssueTest : public QObject {
    Q_OBJECT

private slots:
    void opensTheRepositoryOfKrtek() {
        QVERIFY(issue(u"Help"_s)
                    .filledIn->toString(QUrl::FullyEncoded)
                    .startsWith(u"https://github.com/atmosphera-dev/krtek/issues/new?title="_s));
    }

    void encodesTitleAndMessage() {
        const QString message = u"Wi-Fi & DNS? \u4e2d\u6587\nline + two"_s;
        const auto made = issue(message, u"API & unreachable?"_s);
        const auto items = QUrlQuery(*made.filledIn).queryItems();
        QCOMPARE(items.size(), 2);
        QCOMPARE(items[0].first, u"title"_s);
        QCOMPARE(items[1].first, u"body"_s);
        QCOMPARE(valueOf(made, u"title"_s), u"API & unreachable?"_s);
        QCOMPARE(valueOf(made, u"body"_s), message + u"\n\n"_s + details);
        QCOMPARE(valueOf(made, u"body"_s), made.body);
    }

    // Whatever a QUrl does with it on the way to the browser.
    void keepsEverySign() {
        QString message;
        for (char16_t sign = 0x20; sign < 0x7f; ++sign)
            message += QChar(sign);
        message += u"\t%41 %2B %0A \u00e4 \U0001f994\n\n"_s;
        const auto made = issue(message, message);
        const QByteArray sent = made.filledIn->toString(QUrl::FullyEncoded).toLatin1();
        const auto start = sent.indexOf("&body=");
        QCOMPARE(sent.count('&'), 1);
        QCOMPARE(sent.count('+'), 0);
        QCOMPARE(sent.count('#'), 0);
        QCOMPARE(QUrl::fromPercentEncoding(sent.sliced(start + 6)), made.body);
    }

    void hasOnlyTheDetailsWithoutAMessage() { QCOMPARE(issue({}).body, details); }

    void changesNothingThatTheUserWrote() {
        const QString message = u" Account 1234567890123456 or 1234 5678 9012 3456 "_s;
        QCOMPARE(issue(message).body, message + u"\n\n"_s + details);
    }

    void neverShortensALongText() {
        const QString message = u"\U0001f994 & \u4e2d\u6587\n"_s.repeated(2000);
        QVERIFY(!issue(message).filledIn);
        QCOMPARE(issue(message).body, message + u"\n\n"_s + details);
    }

    void usesLinksOfUpTo4096Signs() {
        const auto length = [](qsizetype letters) {
            const auto link = issue(QString(letters, u'a')).filledIn;
            return link ? link->toEncoded().size() : 0;
        };
        const auto most = 4096 - length(1) + 1;
        QCOMPARE(length(most), 4096);
        QCOMPARE(length(most + 1), 0);
    }

    void hasNoLinkForHalfASign() {
        for (const char16_t half : {u'\xd800', u'\xdc00'}) {
            const QString text = u"isolated "_s + QChar(half);
            QVERIFY(!issue(text).filledIn);
            QCOMPARE(issue(text).body, text + u"\n\n"_s + details);
            QVERIFY(!issue(u"message"_s, text).filledIn);
        }
    }

    void neverGoesToMullvad() {
        QCOMPARE(newIssuePage, QUrl(u"https://github.com/atmosphera-dev/krtek/issues/new"_s));
    }
};

QTEST_GUILESS_MAIN(SupportIssueTest)
#include "tst_support-issue.moc"

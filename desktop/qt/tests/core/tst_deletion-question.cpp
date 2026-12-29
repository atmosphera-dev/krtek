// SPDX-License-Identifier: GPL-3.0-or-later
#include "private-networks/deletion-question.h"

#include <QSignalSpy>
#include <QTest>

using namespace Qt::StringLiterals;
using krtek::networks::DeletionQuestion;

namespace {

const QString first = u"first"_s;
const QString second = u"second"_s;

} // namespace

class DeletionQuestionTest : public QObject {
    Q_OBJECT

private slots:
    void closesWhenItIsDeleted() {
        DeletionQuestion question;
        QSignalSpy deleted(&question, &DeletionQuestion::deleted);
        QVERIFY(!question.confirm());
        question.ask(first);
        QVERIFY(question.isOpen());
        QVERIFY(question.confirm());
        QVERIFY(question.isOpen());
        // Once is enough.
        QVERIFY(!question.confirm());
        question.finish(true);
        QVERIFY(!question.isOpen());
        QCOMPARE(question.key(), first);
        QCOMPARE(deleted.size(), 1);
    }

    void staysOpenToSayWhatWentWrong() {
        DeletionQuestion question;
        question.ask(first);
        question.confirm();
        question.finish(false);
        QVERIFY(question.isOpen());
        QVERIFY(question.hasFailed());
        QVERIFY(question.confirm());
        QVERIFY(!question.hasFailed());
        question.finish(false);
        question.cancel();
        question.ask(second);
        QVERIFY(!question.hasFailed());
    }

    // X-42: the settings come a moment later than the answer.
    void neverShowsAgainForWhatIsDeleted() {
        DeletionQuestion question;
        question.setExisting({first, second});
        question.ask(first);
        question.confirm();
        question.finish(true);
        question.ask(first);
        QVERIFY(!question.isOpen());
        QVERIFY(question.isDeleted(first));
        question.setExisting({first, second});
        question.ask(first);
        QVERIFY(!question.isOpen());
        question.ask(second);
        QVERIFY(question.isOpen());
        question.setExisting({second});
        // Somebody has put it back.
        question.setExisting({first, second});
        question.ask(first);
        QVERIFY(question.isOpen());
        QCOMPARE(question.key(), first);
    }

    void remembersEverythingThatIsDeletedUntilItIsGone() {
        DeletionQuestion question;
        for (const QString &key : {first, second}) {
            question.ask(key);
            question.confirm();
            question.finish(true);
        }
        question.setExisting({first, second});
        for (const QString &key : {first, second}) {
            question.ask(key);
            QVERIFY(!question.isOpen());
        }
        question.setExisting({second});
        QVERIFY(!question.isDeleted(first));
        QVERIFY(question.isDeleted(second));
    }

    // The settings can also come before the answer.
    void asksAboutWhatCameBackAfterItWasGoneBeforeTheAnswer() {
        DeletionQuestion question;
        question.setExisting({first});
        question.ask(first);
        question.confirm();
        question.setExisting({});
        question.finish(true);
        question.setExisting({first});
        question.ask(first);
        QVERIFY(question.isOpen());
        // This time the answer comes first.
        question.confirm();
        question.finish(true);
        question.ask(first);
        QVERIFY(!question.isOpen());
    }

    void closesWhenTheUserHasAskedForTheSameAgainMeanwhile() {
        DeletionQuestion question;
        QSignalSpy deleted(&question, &DeletionQuestion::deleted);
        question.ask(first);
        question.confirm();
        question.cancel();
        question.ask(first);
        QVERIFY(!question.confirm());
        question.finish(true);
        QVERIFY(!question.isOpen());
        QCOMPARE(deleted.size(), 1);
    }

    void keepsAQuestionAboutSomethingElse() {
        DeletionQuestion question;
        QSignalSpy deleted(&question, &DeletionQuestion::deleted);
        for (const bool worked : {true, false}) {
            question.ask(first);
            question.confirm();
            question.cancel();
            question.ask(second);
            question.finish(worked);
            QVERIFY(question.isOpen());
            QCOMPARE(question.key(), second);
            QVERIFY(!question.hasFailed());
            question.setExisting({});
        }
        QCOMPARE(deleted.size(), 0);
    }
};

QTEST_APPLESS_MAIN(DeletionQuestionTest)
#include "tst_deletion-question.moc"

// SPDX-License-Identifier: GPL-3.0-or-later
// "Import" of test/unit/private-networks/sessions.spec.ts, and so Android's
// HomeTunnelSettingsViewModelTest.
#include "network-fixtures.h"
#include "private-networks/import-session.h"

#include <QPromise>
#include <QSignalSpy>
#include <QTest>

using namespace Qt::StringLiterals;
using namespace krtek;
using namespace krtek::networks;
using namespace krtek::networks::fixtures;

namespace {

using PreviewResult = Result<ImportPreview, ImportError>;
using ConfirmResult = Result<Done, ImportError>;

// Answers at once, or later when a test holds the answer back.
struct FakeImportCalls : ImportCalls {
    bool isSupported = true;
    PreviewResult preview = importPreview();
    ConfirmResult confirmation = Done();
    bool holdsPreview = false;
    bool holdsConfirmation = false;
    bool holdsFile = false;
    QPromise<PreviewResult> openPreview;
    QPromise<ConfirmResult> openConfirmation;
    QPromise<ImportContents> openFile;
    QPromise<bool> openReturn;
    int waits = 0;

    QStringList files;
    QList<QByteArray> sent;    // shared with the secret, as in a message to the service
    QList<QByteArray> arrived; // the same, as it was then
    QList<ImportConfirmation> confirmed;
    QStringList cancelled;

    bool canImport() const override { return isSupported; }
    Answer<SecretBytes> readFile(const QString &path) override {
        files << path;
        return answer<ImportContents>(holdsFile, SecretBytes("from the file"), openFile);
    }
    Answer<ImportPreview> previewImport(const SecretBytes &utf8) override {
        sent << utf8.bytes();
        arrived << QByteArray(utf8.bytes().constData(), utf8.bytes().size());
        return answer(holdsPreview, preview, openPreview);
    }
    Answer<ImportPreview> previewManualImport(const SecretTunnel &typed) override {
        sent << typed.tunnel().privateKey.toUtf8();
        arrived << sent.last();
        return answer(holdsPreview, preview, openPreview);
    }
    Answer<Done> confirmImport(const ImportConfirmation &confirmation) override {
        confirmed << confirmation;
        return answer(holdsConfirmation, this->confirmation, openConfirmation);
    }
    Answer<Done> cancelImport(const QString &draftId) override {
        cancelled << draftId;
        return QtFuture::makeReadyValueFuture<ConfirmResult>(Done());
    }

    QFuture<bool> serviceIsBack() override {
        ++waits;
        return answer(true, false, openReturn);
    }

    template <typename Value>
    static QFuture<Value> answer(bool holds, const Value &value, QPromise<Value> &open) {
        if (!holds)
            return QtFuture::makeReadyValueFuture(value);
        open = QPromise<Value>();
        open.start();
        return open.future();
    }
};

template <typename Value> void settle(QPromise<Value> &promise, const Value &value) {
    promise.addResult(value);
    promise.finish();
}

} // namespace

class ImportSessionTest : public QObject {
    Q_OBJECT

private slots:
    void init() {
        m_calls = std::make_unique<FakeImportCalls>();
        m_session = std::make_unique<ImportSession>(*m_calls);
    }
    void cleanup() {
        m_session.reset();
        m_calls.reset();
    }

    void sendsWhatWasPastedAndOverwritesIt() {
        const QString canary = u"PrivateKey = canary"_s;
        m_session->previewText(canary);
        QTRY_VERIFY(state().preview);
        QCOMPARE(m_calls->sent, QList{QByteArray(canary.size(), '\0')});
        m_session->cancel();
        m_session->previewManual({.privateKey = u"canary"_s});
        QCOMPARE(m_calls->sent.last(), "canary");
        QTRY_VERIFY(state().preview);
        QCOMPARE(canary, u"PrivateKey = canary"_s);
    }

    void savesAfterTheReviewWithTheRangesOnlyIfTheyChanged() {
        QSignalSpy saved(m_session.get(), &ImportSession::saved);
        review();
        QCOMPARE(state().ranges, QStringList{u"192.168.0.0/16"_s});
        m_session->confirm(policyWith({}));
        QTRY_COMPARE(saved.size(), 1);
        QCOMPARE(m_calls->confirmed.last().draftId, u"draft-1"_s);
        QVERIFY(!m_calls->confirmed.last().routedRanges);
        QVERIFY(!m_calls->confirmed.last().splitDns);
        QVERIFY(!state().preview);
        // The service has taken it over, so nothing is left to release.
        m_session->cancel();
        QCOMPARE(m_calls->cancelled, QStringList());

        review();
        m_session->setRanges({QString()});
        m_session->confirm(policyWith({}));
        QTRY_COMPARE(saved.size(), 2);
        QCOMPARE(m_calls->confirmed.last().routedRanges, QStringList());
    }

    void sendsASuggestedRangeSinceTheProfileDoesNotHaveIt() {
        m_calls->preview = with(importPreview(), [](auto &preview) { preview.routedRanges = {}; });
        review();
        m_session->confirm(policyWith({}));
        QCOMPARE(m_calls->confirmed.last().routedRanges, QStringList{u"10.8.0.0/24"_s});
    }

    void doesNotSaveRangesThatHaveToBeCorrected() {
        review();
        m_session->setRanges({u"0.0.0.0/0"_s});
        QCOMPARE(importProblem(state(), policyWith({})), EditorProblem::DefaultRoute);
        m_session->confirm(policyWith({}));
        QVERIFY(m_calls->confirmed.isEmpty());
    }

    void savesCompleteSplitDnsTogetherWithTheTunnel() {
        const Policy policy = policyWith({});
        review();
        m_session->setUsesSplitDns(true, policy);
        QCOMPARE(state().splitDns->path, SplitDnsPath::Tunnel);
        QCOMPARE(state().splitDns->resolver, u"10.8.0.1"_s);
        QCOMPARE(importProblem(state(), policy), EditorProblem::SplitDnsIncomplete);
        m_session->setSplitDns(
            with(*state().splitDns, [](auto &draft) { draft.domains = {u"home.arpa"_s}; }));
        // What was filled in stays, for turning it on again.
        m_session->setUsesSplitDns(false, policy);
        QCOMPARE(importProblem(state(), policy), MaybeProblem());
        m_session->setUsesSplitDns(true, policy);
        m_session->confirm(policy);
        QCOMPARE(m_calls->confirmed.last().splitDns, (SplitDns{.enabled = true,
                                                               .suffixes = {u"home.arpa."_s},
                                                               .resolver = u"10.8.0.1"_s,
                                                               .tunnel = SplitDns::Tunnel(),
                                                               .path = SplitDnsPath::Tunnel}));
    }

    void offersNoSplitDnsToAServiceThatCanNotSaveItWithTheTunnel() {
        review();
        m_session->setUsesSplitDns(
            true, with(policyWith({}), [](auto &policy) { policy.supportsSplitDnsPaths = false; }));
        QVERIFY(!state().usesSplitDns);
    }

    void releasesADraftThatArrivesAfterTheUserLeft() {
        m_calls->holdsPreview = true;
        m_session->previewText(u"x"_s);
        QVERIFY(state().isReading);
        m_session->cancel();
        QVERIFY(!state().isReading);
        settle(m_calls->openPreview, m_calls->preview);
        QTRY_COMPARE(m_calls->cancelled, QStringList{u"draft-1"_s});
        QVERIFY(!state().preview);
    }

    void releasesADraftThatArrivesAfterThePageIsGone() {
        m_calls->holdsPreview = true;
        m_session->previewText(u"x"_s);
        m_session.reset();
        settle(m_calls->openPreview, m_calls->preview);
        QTRY_COMPARE(m_calls->cancelled, QStringList{u"draft-1"_s});
    }

    void releasesTheReviewedDraftWithItsPage() {
        review();
        m_session.reset();
        QCOMPARE(m_calls->cancelled, QStringList{u"draft-1"_s});
    }

    // Whoever hears of a change can cancel right away.
    void sendsNothingWhenItIsCancelledAtTheStart() {
        connect(m_session.get(), &ImportSession::changed, m_session.get(), [this] {
            if (state().isReading)
                m_session->cancel();
        });
        m_session->previewText(u"x"_s);
        m_session->previewManual({.privateKey = u"canary"_s});
        m_session->previewFile(u"/home/user/tunnel.conf"_s);
        QCoreApplication::processEvents();
        QVERIFY(m_calls->sent.isEmpty());
        QCOMPARE(m_calls->files, QStringList());
        QVERIFY(!state().preview);
    }

    void savesNothingWhenItIsCancelledAtTheStart() {
        review();
        connect(m_session.get(), &ImportSession::changed, m_session.get(), [this] {
            if (state().isSaving)
                m_session->cancel();
        });
        m_session->confirm(policyWith({}));
        QCoreApplication::processEvents();
        QVERIFY(m_calls->confirmed.isEmpty());
        QCOMPARE(m_calls->cancelled, QStringList{u"draft-1"_s});
        QVERIFY(!state().preview);
    }

    void ignoresAFileThatIsReadAfterTheUserLeft() {
        m_calls->holdsFile = true;
        const auto before = m_session->attempt();
        m_session->previewFile(u"/home/user/tunnel.conf"_s);
        QVERIFY(state().isReading);
        m_session->cancel();
        QVERIFY(m_session->attempt() != before);
        settle<ImportContents>(m_calls->openFile, SecretBytes("late"));
        QCoreApplication::processEvents();
        QVERIFY(m_calls->sent.isEmpty());
        m_calls->holdsFile = false;
        m_session->previewFile(u"/home/user/tunnel.conf"_s);
        QTRY_VERIFY(state().preview);
        QCOMPARE(m_calls->sent.size(), 1);
    }

    void releasesOnlyAfterARunningConfirmation() {
        m_calls->holdsConfirmation = true;
        review();
        m_session->confirm(policyWith({}));
        QVERIFY(state().isSaving);
        m_session->cancel();
        QCoreApplication::processEvents();
        QCOMPARE(m_calls->cancelled, QStringList());
        settle(m_calls->openConfirmation, ConfirmResult(Done()));
        QTRY_COMPARE(m_calls->cancelled, QStringList{u"draft-1"_s});

        review();
        m_session->confirm(policyWith({}));
        m_session.reset();
        QCoreApplication::processEvents();
        QCOMPARE(m_calls->cancelled.size(), 1);
        settle(m_calls->openConfirmation, ConfirmResult(Done()));
        QTRY_COMPARE(m_calls->cancelled.size(), 2);
    }

    void keepsTheReviewAfterAnErrorExceptWhenTheDraftIsGone() {
        const Policy policy = policyWith({});
        review();
        m_calls->confirmation = ImportError{ImportProblem::Unavailable};
        m_session->confirm(policy);
        QTRY_COMPARE(state().failure, ImportError{ImportProblem::Unavailable});
        QVERIFY(canSaveImport(state(), policy));
        m_calls->confirmation = ImportError{ImportProblem::PolicyChanged};
        m_session->confirm(policy);
        QTRY_COMPARE(state().failure, ImportError{ImportProblem::PolicyChanged});
        // The second one replaces the other change.
        QVERIFY(canSaveImport(state(), policy));
        m_calls->confirmation = ImportError{ImportProblem::PreviewExpired};
        m_session->confirm(policy);
        QTRY_COMPARE(state().failure, ImportError{ImportProblem::PreviewExpired});
        QVERIFY(!canSaveImport(state(), policy));
        m_session->confirm(policy);
        QCOMPARE(m_calls->confirmed.size(), 3);
    }

    void saysWhyAConfigurationCouldNotBeRead() {
        m_calls->preview = ImportError{ImportProblem::InvalidSetting, u"MTU"_s};
        m_session->previewText(u"x"_s);
        QTRY_COMPARE(state().failure, (ImportError{ImportProblem::InvalidSetting, u"MTU"_s}));
        QVERIFY(!state().isReading);
        m_session->previewText(QString(maxImportBytes + 1, u'x'));
        QCOMPARE(state().failure, ImportError{ImportProblem::InputTooLarge});
        QCOMPARE(m_calls->sent.size(), 1);
    }

    void sendsItAgainWhenTheServiceIsBack_data() {
        QTest::addColumn<QString>("source");
        for (const auto *source : {"text", "form", "file"})
            QTest::newRow(source) << QString::fromLatin1(source);
    }

    void sendsItAgainWhenTheServiceIsBack() {
        QFETCH(const QString, source);
        m_calls->preview = ImportError{ImportProblem::Unavailable};
        if (source == u"text")
            m_session->previewText(u"canary"_s);
        else if (source == u"form")
            m_session->previewManual({.privateKey = u"canary"_s});
        else
            m_session->previewFile(u"/home/user/tunnel.conf"_s);
        QTRY_COMPARE(m_calls->waits, 1);
        // The page goes on saying that it reads.
        QVERIFY(state().isReading);
        QVERIFY(!state().failure);
        const auto expected = source == u"file" ? "from the file"_ba : "canary"_ba;
        QCOMPARE(m_calls->sent, QList{expected});
        m_calls->preview = importPreview();
        m_calls->holdsPreview = true;
        settle(m_calls->openReturn, true);
        QTRY_COMPARE(m_calls->arrived, (QList{expected, expected}));
        settle(m_calls->openPreview, m_calls->preview);
        QTRY_VERIFY(state().preview);
        QCOMPARE(m_calls->files.size(), source == u"file" ? 1 : 0);
        if (source != u"form")
            QTRY_COMPARE(m_calls->sent.last(), QByteArray(expected.size(), '\0'));
    }

    void saysSoWhenTheServiceStaysAway() {
        m_calls->preview = ImportError{ImportProblem::Unavailable};
        m_session->previewText(u"canary"_s);
        QTRY_COMPARE(m_calls->waits, 1);
        settle(m_calls->openReturn, false);
        QTRY_COMPARE(state().failure, ImportError{ImportProblem::Unavailable});
        QVERIFY(!state().isReading);
        QTRY_COMPARE(m_calls->sent, QList{QByteArray(6, '\0')});
    }

    // Something in it may be why the service has gone.
    void sendsItAgainOnlyOnce() {
        m_calls->preview = ImportError{ImportProblem::Unavailable};
        m_session->previewText(u"canary"_s);
        QTRY_COMPARE(m_calls->waits, 1);
        settle(m_calls->openReturn, true);
        QTRY_COMPARE(state().failure, ImportError{ImportProblem::Unavailable});
        QCOMPARE(m_calls->sent.size(), 2);
        QCOMPARE(m_calls->waits, 1);
    }

    void keepsNothingForTheServiceWhenTheUserLeaves_data() {
        QTest::addColumn<bool>("isPageGone");
        QTest::newRow("cancelled") << false;
        QTest::newRow("page closed") << true;
    }

    void keepsNothingForTheServiceWhenTheUserLeaves() {
        QFETCH(const bool, isPageGone);
        m_calls->preview = ImportError{ImportProblem::Unavailable};
        m_session->previewText(u"canary"_s);
        QTRY_COMPARE(m_calls->waits, 1);
        QCOMPARE(m_calls->sent, QList{"canary"_ba});
        if (isPageGone)
            m_session.reset();
        else
            m_session->cancel();
        QCOMPARE(m_calls->sent, QList{QByteArray(6, '\0')});
        settle(m_calls->openReturn, true);
        QCoreApplication::processEvents();
        QCOMPARE(m_calls->sent.size(), 1);
    }

    void leavesKeysAndFilesAloneForAServiceThatCanNotImport() {
        m_calls->isSupported = false;
        m_session->previewText(u"x"_s);
        QCOMPARE(state().failure, ImportError{ImportProblem::Unsupported});
        m_session->previewFile(u"/home/user/tunnel.conf"_s);
        m_session->previewManual({});
        QVERIFY(m_calls->sent.isEmpty());
        QCOMPARE(m_calls->files, QStringList());
    }

private:
    const ImportState &state() const { return m_session->state(); }
    void review() {
        m_session->previewText(u"x"_s);
        QTRY_VERIFY(state().preview);
    }

    std::unique_ptr<FakeImportCalls> m_calls;
    std::unique_ptr<ImportSession> m_session;
};

QTEST_GUILESS_MAIN(ImportSessionTest)
#include "tst_import-session.moc"

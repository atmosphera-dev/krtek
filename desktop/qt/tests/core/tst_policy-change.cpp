// SPDX-License-Identifier: GPL-3.0-or-later
// From test/unit/private-networks/make-change.spec.ts.
#include "private-networks/policy-change.h"
#include "private-networks/prepared-change.h"

#include <QTest>

using namespace Qt::StringLiterals;
using namespace krtek;
using namespace krtek::networks;
using Step = PolicyChange::Step;
using Kind = PreparedChange::Kind;

namespace {

const Tunnel tunnel{.id = u"1"_s,
                    .importId = u"first-import"_s,
                    .enabled = true,
                    .routedRanges = {u"10.0.0.0/24"_s}};
const Policy shown{.snapshot = 1, .tunnels = {tunnel}};
const QStringList newRanges{u"10.9.0.0/16"_s};

// Settings that others change too, compared as a whole like the service does.
struct TestService {
    using Trouble = std::function<std::optional<PolicyError>(const Policy &)>;

    Policy policy = shown;
    QList<Policy> saves{};
    int reads = 0;
    // What happens instead of saving, one for each save.
    QList<Trouble> trouble{};
    bool reconnected = false;
    bool isAway = false;
    bool unreadable = false;

    // A change from somewhere else.
    void change(const std::function<void(Policy &)> &edit) {
        edit(policy);
        ++policy.snapshot;
    }

    Result<Done, PolicyError> save(const Policy &changed) {
        saves << changed;
        if (!trouble.isEmpty()) {
            if (const auto problem = trouble.takeFirst()(changed))
                return *problem;
        }
        if (changed.snapshot != policy.snapshot)
            return PolicyError::Conflict;
        store(changed);
        return Done();
    }

    void store(const Policy &changed) {
        const auto snapshot = policy.snapshot;
        policy = changed;
        policy.snapshot = snapshot + 1;
    }

    NewestPolicy read() {
        ++reads;
        if (isAway || unreadable)
            return {.unreadable = unreadable};
        return {.policy = policy, .reconnected = reconnected};
    }

    PolicyChange make(const PrepareChange &prepare) {
        PolicyChange change(shown, prepare);
        while (change.next() == Step::Save || change.next() == Step::Read) {
            if (change.next() == Step::Save)
                change.saved(save(change.policy()));
            else
                change.read(read());
        }
        return change;
    }
};

PreparedChange turnOff(const Policy &policy) {
    return prepareTunnelSwitch(policy, tunnel, {.enabled = false});
}

// An editor of the ranges, which must not save over those of somebody else.
PreparedChange editRanges(const Policy &policy) {
    const auto &ranges = policy.tunnels.first().routedRanges;
    if (ranges == newRanges)
        return {.kind = Kind::Unchanged};
    if (ranges != tunnel.routedRanges)
        return {.kind = Kind::Conflict};
    Policy changed = policy;
    changed.tunnels.first().routedRanges = newRanges;
    return {.kind = Kind::Change, .policy = changed};
}

std::optional<PolicyError> lose(const Policy &) {
    return PolicyError::Failed;
}

TestService::Trouble meddle(TestService &service) {
    return [&service](const Policy &) -> std::optional<PolicyError> {
        service.change([](Policy &policy) { policy.enabled = !policy.enabled; });
        return {};
    };
}

} // namespace

class PolicyChangeTest : public QObject {
    Q_OBJECT

private slots:
    void isSavedOnceWhenNothingElseHappens() {
        TestService service;
        QCOMPARE(service.make(turnOff).next(), Step::Success);
        QVERIFY(!service.policy.tunnels.first().enabled);
        QCOMPARE(service.saves.size(), 1);
        QCOMPARE(service.reads, 0);
    }

    void isMadeAgainInTheNewestSettings() {
        TestService service;
        service.change([](Policy &policy) {
            policy.rules = {{.id = u"rule"_s}};
            policy.tunnels.first().throughMullvad = true;
        });
        QCOMPARE(service.make(turnOff).next(), Step::Success);
        QCOMPARE(service.policy.rules.size(), 1);
        QVERIFY(service.policy.tunnels.first().throughMullvad);
        QVERIFY(!service.policy.tunnels.first().enabled);
        QCOMPARE(service.saves.size(), 2);
    }

    void isRepeatedUpToThreeTimes() {
        TestService patient;
        patient.trouble = QList<TestService::Trouble>(3, meddle(patient));
        QCOMPARE(patient.make(turnOff).next(), Step::Success);
        QCOMPARE(patient.saves.size(), 4);
        TestService busy;
        busy.trouble = QList<TestService::Trouble>(10, meddle(busy));
        const auto change = busy.make(turnOff);
        // Nobody changed the switch, so this is not a conflict for the user.
        QCOMPARE(change.next(), Step::Error);
        QCOMPARE(change.error(), PolicyError::Failed);
        QVERIFY(!change.isServiceAway());
        QCOMPARE(busy.saves.size(), 4);
    }

    void namesAConflictThatOnlyTheLastOneBrings() {
        TestService service;
        const TestService::Trouble collide = [&](const Policy &) -> std::optional<PolicyError> {
            service.change(
                [](Policy &policy) { policy.tunnels.first().routedRanges = {u"10.7.0.0/16"_s}; });
            return {};
        };
        service.trouble = {meddle(service), meddle(service), meddle(service), collide};
        const auto change = service.make(editRanges);
        QCOMPARE(change.next(), Step::Conflict);
        QCOMPARE(change.policy(), service.policy);
        QCOMPARE(service.saves.size(), 4);
    }

    void stopsWhenTheSameThingWasChanged() {
        TestService service;
        service.change(
            [](Policy &policy) { policy.tunnels.first().routedRanges = {u"10.7.0.0/16"_s}; });
        const auto change = service.make(editRanges);
        QCOMPARE(change.next(), Step::Conflict);
        QCOMPARE(change.policy(), service.policy);
        QCOMPARE(service.policy.tunnels.first().routedRanges, QStringList{u"10.7.0.0/16"_s});
    }

    void stopsWhenItIsNotPossibleAnyMore() {
        TestService service;
        service.change([](Policy &policy) { policy.rules = {{.id = u"rule"_s}}; });
        const auto change = service.make([](const Policy &policy) {
            return policy.rules.isEmpty() ? editRanges(policy)
                                          : PreparedChange{.kind = Kind::Refused,
                                                           .problem = EditorProblem::RangeIsLocal};
        });
        QCOMPARE(change.next(), Step::Refused);
        QCOMPARE(change.problem(), EditorProblem::RangeIsLocal);
        QCOMPARE(service.saves.size(), 1);
    }

    void succeedsWhenSomebodyElseDidTheSame() {
        TestService service;
        service.change([](Policy &policy) { policy.tunnels.first().enabled = false; });
        QCOMPARE(service.make(turnOff).next(), Step::Success);
        QCOMPARE(service.saves.size(), 1);
    }

    void isNotRepeatedWhenItIsRefused() {
        for (const auto reason : {PolicyError::Invalid, PolicyError::Unsupported}) {
            TestService service;
            service.trouble = {[reason](const Policy &) { return std::optional(reason); }};
            const auto change = service.make(turnOff);
            QCOMPARE(change.next(), Step::Error);
            QCOMPARE(change.error(), reason);
            QCOMPARE(service.saves.size(), 1);
            QCOMPARE(service.reads, 0);
        }
    }

    void isNotRepeatedWhenItCouldNotBeStored() {
        TestService service;
        service.trouble = {lose};
        QCOMPARE(service.make(turnOff).next(), Step::Error);
        QCOMPARE(service.saves.size(), 1);
    }

    void doesNotGoOnWithSettingsThatCanNotBeRead() {
        TestService service;
        service.unreadable = true;
        service.trouble = {[](const Policy &) { return std::optional(PolicyError::Conflict); }};
        const auto change = service.make(turnOff);
        QCOMPARE(change.error(), PolicyError::Failed);
        QVERIFY(!change.isServiceAway());
        QCOMPARE(service.saves.size(), 1);
    }

    void hasWorkedWhenItIsInTheSettingsAfterwards() {
        TestService service;
        service.reconnected = true;
        service.trouble = {[&](const Policy &policy) -> std::optional<PolicyError> {
            service.store(policy);
            return PolicyError::Failed;
        }};
        QCOMPARE(service.make(editRanges).next(), Step::Success);
        QCOMPARE(service.saves.size(), 1);
    }

    void isMadeAgainOnceAfterALostAnswer() {
        TestService service;
        service.reconnected = true;
        service.trouble = {lose};
        QCOMPARE(service.make(turnOff).next(), Step::Success);
        QCOMPARE(service.saves.size(), 2);
        TestService unlucky;
        unlucky.reconnected = true;
        unlucky.trouble = QList<TestService::Trouble>(10, lose);
        QCOMPARE(unlucky.make(turnOff).next(), Step::Error);
        QCOMPARE(unlucky.saves.size(), 2);
    }

    void failsWhenTheServiceStaysAway() {
        TestService service;
        service.isAway = true;
        service.trouble = {lose};
        const auto change = service.make(turnOff);
        QCOMPARE(change.next(), Step::Error);
        QVERIFY(change.isServiceAway());
        QCOMPARE(change.problem(), EditorProblem::ServiceAway);
        QCOMPARE(service.saves.size(), 1);
    }

    // Only what went wrong has something to say.
    void namesWhatToTellTheUser() {
        const auto problemOf = [](PreparedChange::Kind kind) {
            return PolicyChange(shown,
                                [kind](const Policy &) {
                                    return PreparedChange{.kind = kind,
                                                          .problem = EditorProblem::DefaultRoute};
                                })
                .problem();
        };
        QCOMPARE(problemOf(Kind::Unchanged), MaybeProblem());
        QCOMPARE(problemOf(Kind::Change), MaybeProblem());
        QCOMPARE(problemOf(Kind::Conflict), EditorProblem::Conflict);
        QCOMPARE(problemOf(Kind::Refused), EditorProblem::DefaultRoute);
        const auto problemAfter = [](PolicyError error) {
            TestService service;
            service.trouble = {[error](const Policy &) { return std::optional(error); }};
            return service.make(turnOff).problem();
        };
        QCOMPARE(problemAfter(PolicyError::Invalid), EditorProblem::InvalidRule);
        QCOMPARE(problemAfter(PolicyError::Unsupported), EditorProblem::Unsupported);
        QCOMPARE(problemAfter(PolicyError::Failed), EditorProblem::SaveFailed);
        QCOMPARE(problemAfter(PolicyError::DiskFull), EditorProblem::DiskFull);
        QCOMPARE(problemAfter(PolicyError::DiskNotWritable), EditorProblem::DiskNotWritable);
        QCOMPARE(problemAfter(PolicyError::RangeUsedTwice), EditorProblem::RangeUsedTwice);
    }
};

QTEST_APPLESS_MAIN(PolicyChangeTest)
#include "tst_policy-change.moc"

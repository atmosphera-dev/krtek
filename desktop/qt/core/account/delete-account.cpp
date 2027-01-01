// SPDX-License-Identifier: GPL-3.0-or-later
#include "account/delete-account.h"

#include "grouped-text.h"
#include "time-left.h"

using namespace Qt::StringLiterals;

namespace krtek::account {
namespace {

QString withoutBold(QString text) {
    return text.remove(u"<b>"_s).remove(u"</b>"_s);
}

} // namespace

std::optional<DeletionProblem> numberProblem(const QString &typed, const QString &accountNumber) {
    if (accountNumber.isEmpty())
        return DeletionProblem::NumberUnknown;
    if (ungrouped(typed, {}) != accountNumber)
        return DeletionProblem::NumberDiffers;
    return std::nullopt;
}

DeletionProblem deletionProblem(DeletionError error) {
    switch (error) {
    case DeletionError::NumberDiffers:
        return DeletionProblem::NumberDiffers;
    case DeletionError::Unreachable:
        return DeletionProblem::Unreachable;
    case DeletionError::MayBeDeleted:
        return DeletionProblem::MayBeDeleted;
    case DeletionError::Failed:
        break;
    }
    return DeletionProblem::Failed;
}

QString deletionProblemText(DeletionProblem problem, const Catalog &catalog) {
    switch (problem) {
    case DeletionProblem::NumberDiffers:
        return catalog.text(translatable("", "Account number must match"));
    case DeletionProblem::NumberUnknown:
        return catalog.text(
            translatable("", "Unable to verify account number, please contact Mullvad's support"));
    case DeletionProblem::Unreachable:
        return catalog.text(translatable("", "Unable to reach API"));
    case DeletionProblem::MayBeDeleted:
        return catalog.text(
            translatable("", "The API did not answer, so the account may already be deleted"));
    case DeletionProblem::Failed:
        break;
    }
    return catalog.text(
        translatable("", "Failed to delete account, please contact Mullvad's support"));
}

DeletionWarning deletionWarning(const Catalog &catalog) {
    const auto text = [&](const Message &message) { return withoutBold(catalog.text(message)); };
    return {
        .title = text(translatable("", "<b>Warning:</b>")) + u' ' +
                 text(translatable("", "<b>This action cannot be undone.</b>")),
        .consequences = {
            text(translatable("", "<b>You will lose access to this account on all devices.</b>")),
            text(translatable("", "<b>Account recovery will not be possible.</b>"))}};
}

QStringList deletionProblems(const Catalog &catalog) {
    return {deletionProblemText(DeletionProblem::NumberUnknown, catalog),
            deletionProblemText(DeletionProblem::Unreachable, catalog),
            deletionProblemText(DeletionProblem::MayBeDeleted, catalog),
            deletionProblemText(DeletionProblem::Failed, catalog)};
}

QString farewellText(const Catalog &catalog) {
    // The line break is written out in the translations.
    return catalog
        .text(translatable(
            "", "Thanks for being part of Mullvad's community.\\nPrivacy is for the people!"))
        .replace("\\n"_L1, "\n"_L1);
}

QString lostTimeText(const std::optional<QDateTime> &expiry, const QDateTime &now,
                     const Catalog &catalog) {
    if (!expiry)
        return catalog.text(translatable("", "Could not display remaining days."));
    const TimeSpan left(now, *expiry);
    if (left.milliseconds <= 0)
        return {};
    if (left.days() == 0)
        return catalog.text(translatable("account-view", "You will lose your remaining time."));
    return catalog.plural(translatablePlural("", "You will lose your remaining day.",
                                             "You will lose your remaining %d days."),
                          left.days());
}

} // namespace krtek::account

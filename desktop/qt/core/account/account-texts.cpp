// SPDX-License-Identifier: GPL-3.0-or-later
#include "account/account-texts.h"

#include "date-text.h"
#include "grouped-text.h"
#include "time-left.h"

#include <QRegularExpression>
#include <QTimeZone>

using namespace Qt::StringLiterals;

namespace krtek::account {
namespace {

constexpr int longestNumber = 16;
constexpr int visibleDigits = 4;

QString inGroups(const QString &text) {
    return grouped(text.left(longestNumber), {});
}

} // namespace

QString numberText(const QString &accountNumber) {
    return inGroups(ungrouped(accountNumber, {}));
}

QString maskedNumber(const QString &accountNumber) {
    const QString digits = ungrouped(accountNumber, {});
    const auto hidden = std::max<qsizetype>(digits.size() - visibleDigits, 0);
    return inGroups(QString(hidden, u'\u2022') + digits.sliced(hidden));
}

bool looksLikeAccountNumber(const QString &text) {
    static const QRegularExpression pattern(u"\\A[0-9]{10,16}\\z"_s);
    return pattern.match(text).hasMatch();
}

PaidUntil paidUntil(const std::optional<QDateTime> &expiry, const QDateTime &now,
                    const Catalog &catalog) {
    if (!expiry)
        return {.text = catalog.text(translatable("account-view", "Currently unavailable"))};
    if (hasExpired(*expiry, now))
        return {.text = catalog.text(translatable("connect-view", "Out of time")), .isOver = true};
    return {.text = dateText(*expiry, catalog)};
}

QString timeAddedText(const std::optional<QDateTime> &expiry, std::optional<qint64> secondsAdded,
                      const Catalog &catalog) {
    const QString until = expiry ? dateText(*expiry, catalog) : QString();
    if (!secondsAdded)
        return catalog.text(translatable("", "Account paid until %(expiry)s."),
                            {{u"expiry"_s, until}});
    const auto start = QDateTime::fromMSecsSinceEpoch(0, QTimeZone::UTC);
    const QString duration =
        timeText(start, start.addSecs(*secondsAdded), catalog, {.months = true, .capital = true});
    return catalog.text(translatable("", "%(duration)s was added, account paid until %(expiry)s."),
                        {{u"duration"_s, duration}, {u"expiry"_s, until}});
}

} // namespace krtek::account

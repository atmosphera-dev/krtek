// SPDX-License-Identifier: GPL-3.0-or-later
// Problems are reported as public issues on GitHub. The app sends nothing: the user opens a link.
#pragma once

#include <QUrl>

#include <optional>

namespace krtek::desktop {

// The page where a new issue is written.
inline const QUrl
    newIssuePage(QStringLiteral("https://github.com/atmosphera-dev/krtek/issues/new"));

// The whole text that goes out. The review, the browser and the clipboard have the same one.
struct SupportIssue {
    QString title{};
    QString body{};
    // Fills in title and body. Missing if the user has to paste the text.
    std::optional<QUrl> filledIn{};

    bool operator==(const SupportIssue &) const = default;
};

SupportIssue supportIssue(const QString &title, const QString &message, const QString &appVersion);

} // namespace krtek::desktop

// SPDX-License-Identifier: GPL-3.0-or-later
#include "desktop/support-issue.h"

using namespace Qt::StringLiterals;

namespace krtek::desktop {
namespace {

// GitHub gives up on longer links. A text is never shortened because of that.
constexpr qsizetype longestLink = 4096;

std::optional<QUrl> filledInLink(const QString &title, const QString &body) {
    // Half a character can't be in a link. In the clipboard it stays.
    if (!title.isValidUtf16() || !body.isValidUtf16())
        return {};
    const QByteArray link = newIssuePage.toEncoded() + "?title=" + QUrl::toPercentEncoding(title) +
                            "&body=" + QUrl::toPercentEncoding(body);
    if (link.size() > longestLink)
        return {};
    return QUrl::fromEncoded(link, QUrl::StrictMode);
}

} // namespace

SupportIssue supportIssue(const QString &title, const QString &message, const QString &appVersion) {
    const QString details = u"App version: "_s + appVersion + u"\nPlatform: linux"_s;
    const QString body = message.isEmpty() ? details : message + u"\n\n"_s + details;
    return {.title = title, .body = body, .filledIn = filledInLink(title, body)};
}

} // namespace krtek::desktop

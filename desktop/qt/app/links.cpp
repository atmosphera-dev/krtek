// SPDX-License-Identifier: GPL-3.0-or-later
#include "links.h"

#include <QDBusMessage>
#include <QDBusPendingCallWatcher>
#include <QLoggingCategory>
#include <QProcess>

using namespace Qt::StringLiterals;

namespace krtek::app {
namespace {

Q_LOGGING_CATEGORY(log, "krtek.links")

} // namespace

Links::Links(service::DaemonClient &client, const QDBusConnection &bus, Fallback fallback,
             QObject *parent)
    : QObject(parent), m_client(client), m_bus(bus), m_fallback(std::move(fallback)) {}

void Links::open(const QUrl &url) {
    auto question = QDBusMessage::createMethodCall(
        u"org.freedesktop.portal.Desktop"_s, u"/org/freedesktop/portal/desktop"_s,
        u"org.freedesktop.portal.OpenURI"_s, u"OpenURI"_s);
    question << QString() << url.toString(QUrl::FullyEncoded) << QVariantMap();
    auto *answer = new QDBusPendingCallWatcher(m_bus.asyncCall(question), this);
    connect(answer, &QDBusPendingCallWatcher::finished, this, [this, answer, url] {
        answer->deleteLater();
        if (answer->isError())
            m_fallback(url);
    });
}

QFuture<void> Links::openWithLogin(const QUrl &url) {
    return m_client.getWwwAuthToken().then(
        this, [this, url](const Result<QString, service::CallError> &result) {
            if (!result)
                qCWarning(log).noquote() << "No login for the page:" << result.error().message;
            QUrl withToken = url;
            const QString token = result ? result.value() : QString();
            withToken.setQuery("token="_L1 + QString::fromLatin1(QUrl::toPercentEncoding(token)));
            open(withToken);
        });
}

void Links::openFile(const QString &path) {
    m_fallback(QUrl::fromLocalFile(path));
}

void Links::xdgOpen(const QUrl &url) {
    if (!QProcess::startDetached(u"xdg-open"_s, {url.toString(QUrl::FullyEncoded)}))
        qCWarning(log) << "There is no program to open links";
}

} // namespace krtek::app

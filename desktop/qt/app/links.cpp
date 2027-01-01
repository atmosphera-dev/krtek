// SPDX-License-Identifier: GPL-3.0-or-later
#include "links.h"

#include "portal-request.h"

#include <QLoggingCategory>
#include <QProcess>
#include <QPromise>

using namespace Qt::StringLiterals;

namespace krtek::app {
namespace {

Q_LOGGING_CATEGORY(log, "krtek.links")

} // namespace

Links::Links(service::DaemonClient &client, const QDBusConnection &bus, ClaimWindow claimWindow,
             Fallback fallback, QObject *parent)
    : QObject(parent), m_client(client), m_bus(bus), m_claimWindow(std::move(claimWindow)),
      m_fallback(std::move(fallback)) {}

QFuture<void> Links::open(const QUrl &url) {
    // The portal may ask with which program.
    auto *request = new PortalRequest(m_bus, m_claimWindow,
                                      {.portal = u"OpenURI"_s,
                                       .method = u"OpenURI"_s,
                                       .subject = url.toString(QUrl::FullyEncoded)},
                                      this);
    const auto asked = std::make_shared<QPromise<void>>();
    asked->start();
    connect(request, &PortalRequest::accepted, this, [asked] { asked->finish(); });
    connect(request, &PortalRequest::refused, this, [this, url, asked] {
        m_fallback(url);
        asked->finish();
    });
    connect(request, &PortalRequest::refused, request, &QObject::deleteLater);
    connect(request, &PortalRequest::answered, request, &QObject::deleteLater);
    connect(request, &PortalRequest::lost, request, &QObject::deleteLater);
    return asked->future();
}

QFuture<void> Links::openWithLogin(const QUrl &url) {
    return m_client.getWwwAuthToken()
        .then(this,
              [this, url](const Result<QString, service::CallError> &result) {
                  if (!result)
                      qCWarning(log).noquote()
                          << "No login for the page:" << result.error().message;
                  QUrl withToken = url;
                  const QString token = result ? result.value() : QString();
                  withToken.setQuery("token="_L1 +
                                     QString::fromLatin1(QUrl::toPercentEncoding(token)));
                  return open(withToken);
              })
        .unwrap();
}

void Links::openFile(const QString &path) {
    m_fallback(QUrl::fromLocalFile(path));
}

void Links::xdgOpen(const QUrl &url) {
    if (!QProcess::startDetached(u"xdg-open"_s, {url.toString(QUrl::FullyEncoded)}))
        qCWarning(log) << "There is no program to open links";
}

} // namespace krtek::app

// SPDX-License-Identifier: GPL-3.0-or-later
#include "file-chooser.h"

#include <QCoreApplication>
#include <QDBusArgument>
#include <QDBusMetaType>
#include <QDBusPendingCallWatcher>
#include <QDBusPendingReply>
#include <QDir>
#include <QFile>
#include <QUrl>

#include <utility>

using namespace Qt::StringLiterals;

namespace krtek::app {
namespace {

const QString portalName = u"org.freedesktop.portal.Desktop"_s;
const QString portalPath = u"/org/freedesktop/portal/desktop"_s;
const QString requestInterface = u"org.freedesktop.portal.Request"_s;

// The types that a dialog offers, as the portal wants them: a name with its patterns.
struct FilePattern {
    uint kind = 0; // a pattern, and no MIME type
    QString pattern{};
};
struct FileType {
    QString name{};
    QList<FilePattern> patterns{};
};

QDBusArgument &operator<<(QDBusArgument &out, const FilePattern &from) {
    out.beginStructure();
    out << from.kind << from.pattern;
    out.endStructure();
    return out;
}

const QDBusArgument &operator>>(const QDBusArgument &in, FilePattern &to) {
    in.beginStructure();
    in >> to.kind >> to.pattern;
    in.endStructure();
    return in;
}

QDBusArgument &operator<<(QDBusArgument &out, const FileType &from) {
    out.beginStructure();
    out << from.name << from.patterns;
    out.endStructure();
    return out;
}

const QDBusArgument &operator>>(const QDBusArgument &in, FileType &to) {
    in.beginStructure();
    in >> to.name >> to.patterns;
    in.endStructure();
    return in;
}

QVariantMap portalOptions(const FileQuestion &question) {
    // The portal wants the bytes of the path, with a zero at the end.
    QVariantMap options{{u"current_folder"_s, QFile::encodeName(QDir::homePath()).append('\0')}};
    if (!question.acceptText.isEmpty())
        options.insert(u"accept_label"_s, question.acceptText);
    if (!question.pattern.isEmpty())
        options.insert(u"filters"_s, QVariant::fromValue(QList<FileType>{
                                         {.name = question.typeName,
                                          .patterns = {{.pattern = question.pattern}}}}));
    return options;
}

} // namespace

FileChooser::FileChooser(const QDBusConnection &bus, QObject *parent)
    : QObject(parent), m_bus(bus), m_portal(portalName, bus) {
    qDBusRegisterMetaType<FilePattern>();
    qDBusRegisterMetaType<QList<FilePattern>>();
    qDBusRegisterMetaType<FileType>();
    qDBusRegisterMetaType<QList<FileType>>();
    // A portal that ends takes its dialog and the answer along.
    connect(&m_portal, &QDBusServiceWatcher::serviceOwnerChanged, this,
            [this](const QString &, const QString &oldOwner) {
                if (m_isAccepted && !oldOwner.isEmpty())
                    finish(Outcome::Cancelled);
            });
}

bool FileChooser::open(const Finished &finished, const FileQuestion &question) {
    if (isOpen())
        return false;
    m_finished = finished;
    const QString token = u"krtek%1_%2"_s.arg(QCoreApplication::applicationPid()).arg(++m_count);
    // Listens before it asks, so that no answer is missed.
    const QString sender = m_bus.baseService().mid(1).replace(u'.', u'_');
    listenTo(portalPath + u"/request/%1/%2"_s.arg(sender, token));

    auto options = portalOptions(question);
    options.insert(u"handle_token"_s, token);
    auto call = QDBusMessage::createMethodCall(
        portalName, portalPath, u"org.freedesktop.portal.FileChooser"_s, u"OpenFile"_s);
    call << QString() << QString() << options;
    auto *answer = new QDBusPendingCallWatcher(m_bus.asyncCall(call), this);
    connect(answer, &QDBusPendingCallWatcher::finished, this, [this, answer, count = m_count] {
        answer->deleteLater();
        const QDBusPendingReply<QDBusObjectPath> reply = *answer;
        if (!isOpen() || count != m_count)
            return;
        if (reply.isError())
            return finish(Outcome::NoPortal);
        m_isAccepted = true;
        if (reply.value().path() != m_request)
            listenTo(reply.value().path()); // an old portal chooses its own path
    });
    return true;
}

void FileChooser::listenTo(const QString &request) {
    const auto slot = SLOT(onResponse(uint, QVariantMap, QDBusMessage));
    if (!m_request.isEmpty())
        m_bus.disconnect(portalName, m_request, requestInterface, u"Response"_s, this, slot);
    m_request = request;
    if (!m_request.isEmpty())
        m_bus.connect(portalName, m_request, requestInterface, u"Response"_s, this, slot);
}

void FileChooser::onResponse(uint code, const QVariantMap &results, const QDBusMessage &message) {
    if (message.path() != m_request)
        return;
    const auto uris = qdbus_cast<QStringList>(results.value(u"uris"_s));
    if (code == 0 && !uris.isEmpty())
        finish(Outcome::Chosen, QUrl(uris.first(), QUrl::StrictMode).toLocalFile());
    else
        finish(Outcome::Cancelled);
}

void FileChooser::finish(Outcome outcome, const QString &path) {
    listenTo({});
    m_isAccepted = false;
    std::exchange(m_finished, nullptr)(outcome, path);
    if (outcome != Outcome::NoPortal)
        emit closed();
}

} // namespace krtek::app

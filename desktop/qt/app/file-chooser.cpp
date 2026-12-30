// SPDX-License-Identifier: GPL-3.0-or-later
#include "file-chooser.h"

#include <QDBusArgument>
#include <QDBusMetaType>
#include <QDir>
#include <QFile>
#include <QUrl>

#include <utility>

using namespace Qt::StringLiterals;

namespace krtek::app {
namespace {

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

FileChooser::FileChooser(const QDBusConnection &bus, ClaimWindow claimWindow, QObject *parent)
    : QObject(parent), m_bus(bus), m_claimWindow(std::move(claimWindow)) {
    qDBusRegisterMetaType<FilePattern>();
    qDBusRegisterMetaType<QList<FilePattern>>();
    qDBusRegisterMetaType<FileType>();
    qDBusRegisterMetaType<QList<FileType>>();
}

bool FileChooser::open(const Finished &finished, const FileQuestion &question) {
    if (isOpen())
        return false;
    m_finished = finished;
    m_request = new PortalRequest(
        m_bus, m_claimWindow,
        {.portal = u"FileChooser"_s, .method = u"OpenFile"_s, .options = portalOptions(question)},
        this);
    connect(m_request, &PortalRequest::refused, this, [this] { finish(Outcome::NoPortal); });
    connect(m_request, &PortalRequest::lost, this, [this] { finish(Outcome::Cancelled); });
    connect(m_request, &PortalRequest::answered, this,
            [this](uint code, const QVariantMap &results) {
                const auto uris = qdbus_cast<QStringList>(results.value(u"uris"_s));
                if (code == 0 && !uris.isEmpty())
                    finish(Outcome::Chosen, QUrl(uris.first(), QUrl::StrictMode).toLocalFile());
                else
                    finish(Outcome::Cancelled);
            });
    return true;
}

void FileChooser::finish(Outcome outcome, const QString &path) {
    m_request->disconnect(this);
    std::exchange(m_request, nullptr)->deleteLater();
    std::exchange(m_finished, nullptr)(outcome, path);
    if (outcome != Outcome::NoPortal)
        emit closed();
}

} // namespace krtek::app

// SPDX-License-Identifier: GPL-3.0-or-later
#include "channel.h"

#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QGrpcChannelOptions>
#include <QGrpcHttp2Channel>
#include <QGrpcOperation>
#include <QRandomGenerator>
#include <QUrl>

using namespace Qt::StringLiterals;

namespace krtek::service {
namespace {

// The list of all servers has 0.6 MB. Qt's own limit is 4 MB, and its first versions have none.
template <typename Options> void setLimits(Options &options) {
    if constexpr (requires { options.setMaximumReceiveMessageSize(quint64()); })
        options.setMaximumReceiveMessageSize(32 * 1024 * 1024);
}

// Otherwise statusDetails() finds nothing in later versions of Qt.
template <typename Options> void keepAllMetadata(Options &options) {
    if constexpr (requires { options.setFilterServerMetadata(false); })
        options.setFilterServerMetadata(false);
}

// A folder that only this user can enter. Its name is a valid host name.
QString makePrivateFolder(const QDir &parent) {
    constexpr auto onlyOwner =
        QFileDevice::ReadOwner | QFileDevice::WriteOwner | QFileDevice::ExeOwner;
    for (int attempt = 0; attempt < 10; ++attempt) {
        const QString name =
            "krtek-"_L1 + QString::number(QRandomGenerator::system()->generate64(), 16);
        if (parent.mkdir(name, onlyOwner))
            return name;
    }
    return {};
}

QByteArray metadataValue(const QGrpcOperation &operation, const QByteArray &key) {
#if QT_VERSION >= QT_VERSION_CHECK(6, 10, 0)
    // An error without an answer has only one block of headers.
    const QByteArray value = operation.serverTrailingMetadata().value(key);
    return value.isEmpty() ? operation.serverInitialMetadata().value(key) : value;
#else
    return operation.metadata().value(key);
#endif
}

} // namespace

std::optional<QString> socketProblem(const QString &socket, std::optional<uint> owner) {
    const QFileInfo file(socket);
    if (!file.exists())
        return u"There is no socket"_s;
    if (owner && file.ownerId() != *owner)
        return u"The socket belongs to the wrong user"_s;
    return {};
}

std::shared_ptr<QGrpcHttp2Channel> openChannel(const QString &socket) {
    QGrpcChannelOptions options;
    setLimits(options);
    keepAllMetadata(options);

    const QDir temporary(QDir::tempPath());
    const QString folder = makePrivateFolder(temporary);
    const QString link = temporary.filePath(folder + "/s"_L1);
    QFile::link(socket, link);
    auto channel =
        std::make_shared<QGrpcHttp2Channel>(QUrl("unix://"_L1 + folder + "/s"_L1), options);
    QFile::remove(link);
    temporary.rmdir(folder);
    return channel;
}

QByteArray statusDetails(const QGrpcOperation &operation) {
    return QByteArray::fromBase64(metadataValue(operation, "grpc-status-details-bin"_ba));
}

} // namespace krtek::service

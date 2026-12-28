// SPDX-License-Identifier: GPL-3.0-or-later
// What Qt GRPC needs help with to talk to the service. Each function is one workaround; the last one
// is decodeStatusMessage(). See also rpc/.
#pragma once

#include <QByteArray>
#include <QString>

#include <memory>
#include <optional>

class QGrpcHttp2Channel;
class QGrpcOperation;

namespace krtek::service {

// Why this socket must not be used, for the log. Nothing if `owner` owns it, or if no owner is asked
// for. Anyone else could listen there in place of the service.
std::optional<QString> socketProblem(const QString &socket, std::optional<uint> owner);

// A channel for one connection. It can't be used again after that connection is lost: Qt 6.8 never
// connects again, and later versions wait longer each time.
//
// Qt sends the host of the URL as :authority, and the service refuses an empty one. With a host, Qt
// looks for the socket in the folder for temporary files. So this makes a private folder there with
// a link to the socket, and removes it when the channel has connected, which is at once.
std::shared_ptr<QGrpcHttp2Channel> openChannel(const QString &socket);

// What the service added to an error for programs. QGrpcStatus doesn't have it.
QByteArray statusDetails(const QGrpcOperation &operation);

} // namespace krtek::service

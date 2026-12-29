// SPDX-License-Identifier: GPL-3.0-or-later
// How the calls of DaemonClient are made. Only for its own files.
#pragma once

#include "connection.h"
#include "daemon-client.h"
#include "policy-store.h"

#include <QPromise>

namespace krtek::service {

using Empty = google::protobuf::Empty;
using Management = Connection::Management;
using Selector = Connection::Selector;

google::protobuf::StringValue toString(const QString &value);
google::protobuf::BoolValue toBool(bool value);
rpc::UUID toUuid(const QString &id);

class DaemonClient::Calls {
public:
    template <typename Client, typename Request>
    using Method = std::unique_ptr<QGrpcCallReply> (Client::*)(const Request &);

    // Makes one call. `read` turns the message of the service into a Result<Value, Error>, `refuse`
    // turns what went wrong into an Error.
    template <typename Message, typename Client, typename Request, typename Read, typename Refuse>
    auto ask(Method<Client, Request> method, const Request &request, Read read, Refuse refuse) {
        using Outcome = std::invoke_result_t<Read, const Message &>;
        const auto promise = std::make_shared<QPromise<Outcome>>();
        const auto future = promise->future();
        promise->start();
        const auto finish = [promise](Outcome outcome) {
            promise->addResult(std::move(outcome));
            promise->finish();
        };
        if (!connection) {
            finish(refuse(CallError{.code = StatusCode::NoConnection,
                                    .message = QStringLiteral("There is no connection")}));
            return future;
        }
        connection->call(
            [method, request](Connection &over) {
                if constexpr (std::is_same_v<Client, Selector>)
                    return (over.selector().*method)(request);
                else
                    return (over.management().*method)(request);
            },
            [finish, read, refuse](const QGrpcCallReply *reply, const CallError &error) {
                if (!reply)
                    return finish(refuse(error));
                const auto message = reply->read<Message>();
                finish(message ? Outcome(read(*message)) : Outcome(refuse(unreadable())));
            });
        return future;
    }

    // For errors that keep the code and message of the service. `convert` gives a value, or nothing
    // for a message without the parts that every service sends.
    template <typename Message, typename Client, typename Request, typename Convert>
    auto askFor(Method<Client, Request> method, const Request &request, Convert convert) {
        using Value = typename std::invoke_result_t<Convert, const Message &>::value_type;
        return ask<Message>(
            method, request,
            [convert](const Message &message) -> Result<Value, CallError> {
                auto value = convert(message);
                if (!value)
                    return unreadable();
                return std::move(*value);
            },
            [](const CallError &error) { return error; });
    }

    // For answers that say nothing but that it worked.
    template <typename Message = Empty, typename Request, typename Refuse>
    auto tell(Method<Management, Request> method, const Request &request, Refuse refuse) {
        using Error = std::invoke_result_t<Refuse, const CallError &>;
        return ask<Message>(
            method, request, [](const Message &) -> Result<Done, Error> { return Done{}; }, refuse);
    }
    template <typename Message = Empty, typename Request>
    auto tell(Method<Management, Request> method, const Request &request) {
        return tell<Message>(method, request, [](const CallError &error) { return error; });
    }

    Answer<QString> askText(Method<Management, Empty> method);
    Answer<bool> askBool(Method<Management, Empty> method);

    // A result that did not even need the service.
    template <typename Outcome> static QFuture<Outcome> answer(Outcome outcome) {
        return QtFuture::makeReadyValueFuture(std::move(outcome));
    }

    static CallError unreadable();

    Connection *connection = nullptr;
    PolicyStore policies;
};

} // namespace krtek::service

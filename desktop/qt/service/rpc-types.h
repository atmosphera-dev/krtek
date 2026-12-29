// SPDX-License-Identifier: GPL-3.0-or-later
// The types generated from the protos. Only for the files of this folder and their tests.
#pragma once

#include "management_interface.qpb.h"
#include "relay_selector.qpb.h"

namespace krtek::service {

namespace rpc {
using namespace mullvad_daemon::management_interface;

// Qt puts an enum that is in no message into a namespace of its own.
using AfterDisconnect = AfterDisconnectGadget::AfterDisconnect;
using FeatureIndicator = FeatureIndicatorGadget::FeatureIndicator;
using IpVersion = IpVersionGadget::IpVersion;
using Ownership = OwnershipGadget::Ownership;
using SplitDnsPathMode = SplitDnsPathModeGadget::SplitDnsPathMode;
using TransportProtocol = TransportProtocolGadget::TransportProtocol;
} // namespace rpc

namespace selector = mullvad_daemon::relay_selector;

// Has to be called before the first message is read. The generated code registers its types while the
// program starts, but in an order that leaves out some of them. A list of such an enum, for example
// the features of a connection, would be read as empty.
void registerMessages();

// A field that can be missing, or an empty value: valueOf(place, &Place::hasCity, &Place::city).
//
// Never read such a field without asking first. Reading a missing optional value ends the program in
// a debug build. Reading a missing part adds an empty one, to this message and to all its copies.
template <typename Message, typename Value>
Value valueOf(const Message &message, bool (Message::*has)() const, Value (Message::*get)() const) {
    return (message.*has)() ? (message.*get)() : Value();
}
template <typename Message, typename Value>
Value valueOf(const Message &message, bool (Message::*has)() const,
              const Value &(Message::*get)() const &) {
    return (message.*has)() ? (message.*get)() : Value();
}

} // namespace krtek::service

// SPDX-License-Identifier: GPL-3.0-or-later
#include "rpc-types.h"

#include <QtProtobuf/qprotobufregistration.h>

namespace krtek::service {

void registerMessages() {
    qRegisterProtobufTypes();
}

} // namespace krtek::service

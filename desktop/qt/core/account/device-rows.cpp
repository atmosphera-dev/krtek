// SPDX-License-Identifier: GPL-3.0-or-later
#include "account/device-rows.h"

#include "capital-letters.h"

#include <algorithm>

using namespace Qt::StringLiterals;

namespace krtek::account {

QList<DeviceRow> deviceRows(const QList<Device> &devices, const QString &currentName,
                            const QSet<QString> &removing, const Catalog &catalog) {
    QList<DeviceRow> rows;
    for (const auto &device : devices) {
        const QString day = device.created.toUTC().toString(u"yyyy-MM-dd"_s);
        rows << DeviceRow{
            .id = device.id,
            .name = deviceNameText(device.name),
            .created = catalog.text(translatable("device-management", "Created: %(createdDate)s"),
                                    {{u"createdDate"_s, day}}),
            .isCurrent = !currentName.isEmpty() && device.name == currentName,
            .isRemoving = removing.contains(device.id),
            .removeName =
                catalog.text(translatable("accessibility", "Remove device named %(deviceName)s"),
                             {{u"deviceName"_s, device.name}})};
    }
    std::ranges::stable_partition(rows, &DeviceRow::isCurrent);
    return rows;
}

QString removeQuestion(const QString &deviceName, const Catalog &catalog) {
    return catalog.styled(translatable("device-management", "Remove <em>%(deviceName)s?</em>"),
                          {{u"deviceName"_s, deviceNameText(deviceName)}});
}

} // namespace krtek::account

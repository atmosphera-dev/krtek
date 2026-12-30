// SPDX-License-Identifier: GPL-3.0-or-later
#include "settings/dns-editing.h"

#include "settings/loose-address.h"

namespace krtek::settings {

void ReplacedAddresses::add(const QString &old, const QString &address) {
    if (old == address)
        return;
    forget(address);
    m_next.insert(old, address);
}

void ReplacedAddresses::forget(const QString &address) {
    const QString next = m_next.take(address);
    // What led to it goes on to where it led.
    for (auto entry = m_next.begin(); entry != m_next.end();) {
        if (entry.value() != address)
            ++entry;
        else if (next.isEmpty())
            entry = m_next.erase(entry);
        else
            *entry++ = next;
    }
}

QString ReplacedAddresses::currentOf(QString address, const QStringList &stored) const {
    while (!stored.contains(address) && m_next.contains(address))
        address = m_next.value(address);
    return address;
}

void DnsEditing::setOptions(const DnsOptions &options) {
    if (!options.addresses.isEmpty())
        m_addingSave = 0;
    if (options.addresses != m_options.addresses) {
        m_isAwaited = false;
        // The field belongs to an address, and another app has changed the list.
        if (m_field >= 0 && !isSaving() &&
            options.addresses.value(m_field) != m_options.addresses.value(m_field)) {
            m_field = noField;
            m_question.clear();
        }
    }
    m_options = options;
    emit changed();
}

QList<AddressRow> DnsEditing::rows() const {
    QList<AddressRow> rows;
    for (const auto &address : m_options.addresses) {
        const bool isEdited = rows.size() == m_field;
        rows.append({.key = QString::number(rows.size()),
                     .address = address,
                     .isEdited = isEdited,
                     .isInvalid = isEdited && m_isInvalid});
    }
    return rows;
}

bool DnsEditing::isAvailable() const {
    return m_options.state == DnsState::Custom || !isBlockingAny(m_options);
}

void DnsEditing::openField(qsizetype field) {
    m_field = field;
    m_openSave = 0;
    m_isInvalid = false;
    m_question.clear();
    emit changed();
}

void DnsEditing::setOn(bool on) {
    // The first address may be on its way.
    const bool hasAddresses = !m_options.addresses.isEmpty() || m_addingSave != 0;
    if (hasAddresses)
        emit changeRequested([on](const DnsOptions &newest) { return withCustomDns(newest, on); });
    if (!on) {
        m_isAwaited = false;
        openField(noField);
    } else if (!hasAddresses)
        openField(newAddress);
}

void DnsEditing::add() {
    openField(newAddress);
}

void DnsEditing::edit(qsizetype row) {
    openField(row);
}

void DnsEditing::remove(qsizetype row) {
    emit changeRequested([address = m_options.addresses.value(row),
                          replaced = m_replaced](const DnsOptions &newest) {
        const auto current = replaced->currentOf(address, newest.addresses);
        // The same row can be removed twice, and another one can get this address.
        replaced->forget(current);
        return withoutAddress(newest, current);
    });
}

void DnsEditing::onTyped() {
    if (!m_isInvalid)
        return;
    m_isInvalid = false;
    emit changed();
}

void DnsEditing::submit(const QString &text) {
    if (isSaving() || m_field == noField)
        return;
    const auto address = withoutLeadingZeros(text);
    if (m_field >= 0 && address == m_options.addresses.value(m_field)) {
        openField(noField);
        return;
    }
    const auto kind = addressKind(address);
    m_isInvalid = kind == AddressKind::Invalid || m_options.addresses.contains(address);
    if (!m_isInvalid && kind == AddressKind::Public) {
        save(address);
        return;
    }
    if (!m_isInvalid)
        m_question = address;
    emit changed();
}

void DnsEditing::leave() {
    if (m_field != noField && !asks() && !isSaving())
        openField(noField);
}

void DnsEditing::confirm() {
    const auto address = std::exchange(m_question, {});
    if (!address.isEmpty())
        save(address);
}

void DnsEditing::refuse() {
    m_question.clear();
    emit changed();
}

void DnsEditing::save(const QString &address) {
    m_openSave = ++m_lastSave;
    emit changed();
    if (isAdding()) {
        m_addingSave = m_openSave;
        emit saveRequested(m_openSave, [address, replaced = m_replaced](const DnsOptions &newest) {
            if (!newest.addresses.contains(address))
                replaced->forget(address);
            return withAddress(newest, address);
        });
    } else {
        emit saveRequested(m_openSave, [old = m_options.addresses.value(m_field), address,
                                        replaced = m_replaced](const DnsOptions &newest) {
            const auto current = replaced->currentOf(old, newest.addresses);
            const auto changed = withOtherAddress(newest, current, address);
            // Not if the list had the new one already.
            if (changed.addresses != newest.addresses)
                replaced->add(current, address);
            return changed;
        });
    }
}

void DnsEditing::onSaved(int save, bool worked) {
    if (save == m_addingSave && !worked)
        m_addingSave = 0;
    if (save != m_openSave)
        return;
    m_isAwaited = worked && isAdding() && m_options.state != DnsState::Custom;
    openField(noField);
}

} // namespace krtek::settings

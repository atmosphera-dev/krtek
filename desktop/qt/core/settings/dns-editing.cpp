// SPDX-License-Identifier: GPL-3.0-or-later
#include "settings/dns-editing.h"

#include "settings/loose-address.h"

namespace krtek::settings {

void DnsEditing::setOptions(const DnsOptions &options) {
    if (options.addresses != m_options.addresses) {
        m_isAwaited = false;
        // The field belongs to an address, and another app has changed the list.
        if (m_field >= 0 && !m_isSaving &&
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
    m_isInvalid = false;
    m_question.clear();
    emit changed();
}

void DnsEditing::setOn(bool on) {
    if (!m_options.addresses.isEmpty())
        emit changeRequested([on](const DnsOptions &newest) { return withCustomDns(newest, on); });
    if (!on)
        openField(noField);
    else if (m_options.addresses.isEmpty())
        openField(newAddress);
}

void DnsEditing::add() {
    openField(newAddress);
}

void DnsEditing::edit(qsizetype row) {
    openField(row);
}

void DnsEditing::remove(qsizetype row) {
    emit changeRequested([address = m_options.addresses.value(row)](const DnsOptions &newest) {
        return withoutAddress(newest, address);
    });
}

void DnsEditing::onTyped() {
    if (!m_isInvalid)
        return;
    m_isInvalid = false;
    emit changed();
}

void DnsEditing::submit(const QString &address) {
    if (m_isSaving || m_field == noField)
        return;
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
    if (m_field != noField && !asks() && !m_isSaving)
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
    m_isSaving = true;
    emit changed();
    if (isAdding())
        emit changeRequested(
            [address](const DnsOptions &newest) { return withAddress(newest, address); });
    else
        emit changeRequested(
            [old = m_options.addresses.value(m_field), address](const DnsOptions &newest) {
                return withOtherAddress(newest, old, address);
            });
}

void DnsEditing::onSaved(bool worked) {
    if (!std::exchange(m_isSaving, false))
        return;
    m_isAwaited = worked && isAdding() && m_options.state != DnsState::Custom;
    openField(noField);
}

} // namespace krtek::settings

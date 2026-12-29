// SPDX-License-Identifier: GPL-3.0-or-later
#include "private-networks/deletion-question.h"

#include <utility>

namespace krtek::networks {

void DeletionQuestion::ask(const QString &key) {
    if (isDeleted(key))
        return;
    m_key = key;
    m_isOpen = true;
    m_hasFailed = false;
    emit changed();
}

void DeletionQuestion::cancel() {
    close();
    emit changed();
}

bool DeletionQuestion::confirm() {
    if (!m_isOpen || !m_confirmed.isEmpty())
        return false;
    m_confirmed = m_key;
    m_hasFailed = false;
    emit changed();
    return true;
}

// The user can have cancelled meanwhile, and asked about something else or about the same again.
void DeletionQuestion::finish(bool isDeleted) {
    const QString key = std::exchange(m_confirmed, {});
    const bool isShown = m_isOpen && m_key == key;
    if (isDeleted)
        m_deleted = key;
    if (isShown && isDeleted)
        close();
    else if (isShown)
        m_hasFailed = true;
    emit changed();
    if (isShown && isDeleted)
        emit deleted();
}

void DeletionQuestion::setExisting(const QStringList &keys) {
    if (!keys.contains(m_deleted))
        m_deleted.clear();
}

void DeletionQuestion::close() {
    m_isOpen = false;
    m_hasFailed = false;
}

} // namespace krtek::networks

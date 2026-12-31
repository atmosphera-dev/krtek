// SPDX-License-Identifier: GPL-3.0-or-later
#include "copy-mark.h"

#include <QClipboard>
#include <QGuiApplication>

namespace krtek::app {

CopyMark::CopyMark(QObject *parent) : QObject(parent) {
    m_shown.setSingleShot(true);
    m_shown.setInterval(std::chrono::seconds(2));
    connect(&m_shown, &QTimer::timeout, this, &CopyMark::changed);
}

void CopyMark::copy(const QString &text) {
    QGuiApplication::clipboard()->setText(text);
    m_shown.start();
    emit changed();
}

void CopyMark::forget() {
    if (!isCopied())
        return;
    m_shown.stop();
    emit changed();
}

} // namespace krtek::app

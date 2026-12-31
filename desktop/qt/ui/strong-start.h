// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QPointer>
#include <QQuickTextDocument>
#include <QSyntaxHighlighter>
#include <qqmlregistration.h>

namespace krtek::ui {

// Makes the start of a TextEdit bolder, such as the first sentence. The text itself stays without markup,
// also for whoever copies it or listens to it.
class StrongStart : public QSyntaxHighlighter {
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(QQuickTextDocument *of READ of WRITE setOf NOTIFY changed FINAL)
    // In characters
    Q_PROPERTY(int length READ length WRITE setLength NOTIFY changed FINAL)

public:
    explicit StrongStart(QObject *parent = nullptr) : QSyntaxHighlighter(parent) {}

    QQuickTextDocument *of() const { return m_of; }
    void setOf(QQuickTextDocument *of);
    int length() const { return m_length; }
    void setLength(int length);

signals:
    void changed();

protected:
    void highlightBlock(const QString &text) override;

private:
    QPointer<QQuickTextDocument> m_of;
    int m_length = 0;
};

} // namespace krtek::ui

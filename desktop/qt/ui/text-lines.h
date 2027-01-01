// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QPointer>
#include <QQuickTextDocument>
#include <qqmlregistration.h>

namespace krtek::ui {

// What a TextEdit can't do by itself: lines of a fixed height, as Text has them, and forgetting what undo knows.
class TextLines : public QObject {
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(QQuickTextDocument *document READ document WRITE setDocument NOTIFY changed FINAL)
    Q_PROPERTY(qreal height READ height WRITE setHeight NOTIFY changed FINAL)
    // How far below the top of its line Qt puts the letters then.
    Q_PROPERTY(qreal baseline READ baseline NOTIFY changed FINAL)

public:
    using QObject::QObject;

    QQuickTextDocument *document() const { return m_document; }
    void setDocument(QQuickTextDocument *document);
    qreal height() const { return m_height; }
    void setHeight(qreal height);
    qreal baseline() const { return m_height * 0.8; }
    Q_INVOKABLE void forgetUndo();

signals:
    void changed();

private:
    void format();

    QPointer<QQuickTextDocument> m_document;
    qreal m_height = 0;
};

} // namespace krtek::ui

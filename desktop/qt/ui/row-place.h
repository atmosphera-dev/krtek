// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QPointer>
#include <QQuickItem>

namespace krtek::ui {

// Where a row is in its card, for its corners and the line above it: `RowPlace.first`.
class RowPlace : public QObject {
    Q_OBJECT
    QML_ELEMENT
    QML_UNCREATABLE("RowPlace is only attached")
    QML_ATTACHED(RowPlace)
    Q_PROPERTY(bool first READ isFirst NOTIFY changed FINAL)
    Q_PROPERTY(bool last READ isLast NOTIFY changed FINAL)
    // Rows with a gap between them have an outline of their own.
    Q_PROPERTY(bool outlined READ isOutlined NOTIFY changed FINAL)

public:
    using QObject::QObject;
    static RowPlace *qmlAttachedProperties(QObject *row) { return new RowPlace(row); }

    bool isFirst() const { return m_isFirst; }
    bool isLast() const { return m_isLast; }
    bool isOutlined() const { return m_isOutlined; }
    void place(bool isFirst, bool isLast, bool isOutlined);

signals:
    void changed();

private:
    bool m_isFirst = true;
    bool m_isLast = true;
    bool m_isOutlined = true;
};

// Tells the rows in a container their place, also when some of them come, go or hide.
class RowPlaces : public QObject {
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(
        QQuickItem *container READ container WRITE setContainer NOTIFY containerChanged FINAL)
    Q_PROPERTY(bool outlined MEMBER m_isOutlined NOTIFY outlinedChanged FINAL)
    // Something else is above the first row.
    Q_PROPERTY(bool continued MEMBER m_isContinued NOTIFY continuedChanged FINAL)

public:
    explicit RowPlaces(QObject *parent = nullptr);

    QQuickItem *container() const { return m_container; }
    void setContainer(QQuickItem *container);

signals:
    void containerChanged();
    void outlinedChanged();
    void continuedChanged();

private:
    void update();

    QPointer<QQuickItem> m_container;
    bool m_isOutlined = false;
    bool m_isContinued = false;
};

} // namespace krtek::ui

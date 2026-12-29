// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QPointer>
#include <QQuickItem>
#include <QTimer>

namespace krtek::ui {

// Lets the keyboard and screen readers go through a ListView as through any other rows. Qt adds the rows in
// the order in which they are made, forgets the one with the focus when it is scrolled away, and drops the focus
// when its row is removed.
class ListKeeper : public QObject {
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(QQuickItem *list READ list WRITE setList NOTIFY listChanged FINAL)

public:
    explicit ListKeeper(QObject *parent = nullptr);

    QQuickItem *list() const { return m_list; }
    void setList(QQuickItem *list);

    // Places the rows now. A page that is just being made would only do so for the next frame.
    Q_INVOKABLE void layOut();

    // Before the focus moves on: the rows next to it have to be there.
    bool eventFilter(QObject *window, QEvent *event) override;

signals:
    void listChanged();

private slots:
    void watchModel();

private:
    void watchWindow(QQuickWindow *window);
    void sort();
    void onFocusChanged();
    bool hasLostFocus() const;
    void focusNearestRow();
    // Whether Tab, or Backtab with a `step` of -1, stays in the list with the rows that are there now.
    bool hasNextStop(QQuickItem *item, int step) const;
    // Makes the next row that can take the focus. Without one the list stays where it is.
    void makeNextStop(int index, int step);
    // Scrolls as little as needed, and has the row made.
    void showRow(int index);
    // The row that something is in, or nothing.
    QQuickItem *rowOf(QQuickItem *item) const;
    QQuickItem *rowAt(int index) const;

    QPointer<QQuickItem> m_list;
    QPointer<QQuickItem> m_content;
    QPointer<QQuickWindow> m_window;
    QMetaObject::Connection m_windowConnection;
    QPointer<QObject> m_model;
    QTimer m_sort;
    bool m_isInRow = false;
    Qt::FocusReason m_reason = Qt::OtherFocusReason;
};

} // namespace krtek::ui

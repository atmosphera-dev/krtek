// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QBasicTimer>
#include <QPointer>
#include <QQuickItem>

namespace krtek::ui {

// Marks an item that the arrow keys lead to: `RovingStop.selected: isChosen`.
class RovingStop : public QObject {
    Q_OBJECT
    QML_ELEMENT
    QML_UNCREATABLE("RovingStop is only attached")
    QML_ATTACHED(RovingStop)
    Q_PROPERTY(bool selected READ isSelected WRITE setSelected NOTIFY selectedChanged FINAL)

public:
    explicit RovingStop(QObject *item);
    ~RovingStop() override;
    static RovingStop *qmlAttachedProperties(QObject *item) { return new RovingStop(item); }

    bool isSelected() const { return m_isSelected; }
    void setSelected(bool isSelected);

signals:
    void selectedChanged();

private:
    void tellList();

    QPointer<QQuickItem> m_item;
    bool m_isSelected = false;
};

// The focus of a list. Tab stops in it once, at the row that is selected, and the arrow keys, Home and End
// move the focus from there. The list hands its keys to `press`.
class RovingFocus : public QObject {
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(
        QQuickItem *container READ container WRITE setContainer NOTIFY containerChanged FINAL)
    // From the last row to the first.
    Q_PROPERTY(bool wraps MEMBER m_wraps NOTIFY wrapsChanged FINAL)
    // In a menu Tab goes through the rows as well.
    Q_PROPERTY(bool tabsThrough MEMBER m_tabsThrough NOTIFY tabsThroughChanged FINAL)

public:
    using QObject::QObject;

    QQuickItem *container() const { return m_container; }
    void setContainer(QQuickItem *container);

    // Whether the key was about the list.
    Q_INVOKABLE bool press(int key);
    // Goes to the row that is selected, or to the first one.
    Q_INVOKABLE void focusStart();

signals:
    void containerChanged();
    void wrapsChanged();
    void tabsThroughChanged();
    // The keys have moved the focus to this row.
    void moved(QQuickItem *row);

protected:
    void timerEvent(QTimerEvent *event) override;

private:
    friend class RovingStop;
    QList<QQuickItem *> rows() const;
    void updateSoon();
    void update();
    void watchWindow(QQuickWindow *window);

    QPointer<QQuickItem> m_container;
    bool m_wraps = false;
    bool m_tabsThrough = false;
    QBasicTimer m_timer;
};

} // namespace krtek::ui

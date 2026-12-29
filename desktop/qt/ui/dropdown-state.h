// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QObject>
#include <QVariant>
#include <qqmlregistration.h>

namespace krtek::ui {

// Whether the menu of a dropdown is open, and which option is highlighted in it. The focus stays on the
// dropdown, which hands its keys to `press`.
class DropdownState : public QObject {
    Q_OBJECT
    QML_ELEMENT
    // Each is an object with a `value`.
    Q_PROPERTY(QVariantList options MEMBER m_options WRITE setOptions NOTIFY changed FINAL)
    Q_PROPERTY(QVariant value MEMBER m_value WRITE setValue NOTIFY changed FINAL)
    // The option with the value, or -1 when the user has to choose.
    Q_PROPERTY(int selected READ selected NOTIFY changed FINAL)
    Q_PROPERTY(bool open READ isOpen NOTIFY changed FINAL)
    Q_PROPERTY(int highlighted READ highlighted NOTIFY changed FINAL)

public:
    using QObject::QObject;

    void setOptions(const QVariantList &options);
    void setValue(const QVariant &value);
    int selected() const { return m_selected; }
    bool isOpen() const { return m_isOpen; }
    int highlighted() const;

    // Whether the key was about the dropdown. One that is held down goes through the options, but it
    // doesn't open the menu and choose again and again.
    Q_INVOKABLE bool press(int key, bool isRepeated);
    Q_INVOKABLE void show();
    Q_INVOKABLE void close();
    Q_INVOKABLE void highlight(int index);
    Q_INVOKABLE void select(int index);

signals:
    void changed();
    // By the keys. What the mouse points at can be seen already.
    void moved(int index);
    void chosen(const QVariant &value);

private:
    void findSelected();
    int count() const { return static_cast<int>(m_options.size()); }

    QVariantList m_options;
    QVariant m_value;
    int m_selected = -1;
    bool m_isOpen = false;
    int m_highlighted = 0;
};

} // namespace krtek::ui

// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "drawn-item.h"

namespace krtek::ui {

// A wide picture with round corners. The names are those of the files `<name>-illustration.svg`.
class Illustration : public DrawnItem {
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(QString name READ name WRITE setName NOTIFY nameChanged FINAL REQUIRED)

public:
    using DrawnItem::DrawnItem;

    const QString &name() const { return m_name; }
    // Also gives the item the size that the picture was made for.
    void setName(const QString &name);

    QImage draw(QSize pixels, qreal scale) const override;

signals:
    void nameChanged();

private:
    QString m_name;
};

} // namespace krtek::ui

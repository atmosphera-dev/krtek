// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "drawn-item.h"

#include <QColor>

namespace krtek::ui {

// An icon in one color. The names are those of the files in `assets/icons/material`, and those of
// `assets/icons` with "icon-" in front. It only decorates a text or a button that has a name.
class Icon : public DrawnItem {
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(QString name READ name WRITE setName NOTIFY nameChanged FINAL REQUIRED)
    Q_PROPERTY(qreal size READ iconSize WRITE setIconSize NOTIFY iconSizeChanged FINAL)
    Q_PROPERTY(QColor color READ color WRITE setColor NOTIFY colorChanged FINAL)

public:
    explicit Icon(QQuickItem *parent = nullptr);

    const QString &name() const { return m_name; }
    void setName(const QString &name);
    qreal iconSize() const { return implicitWidth(); }
    void setIconSize(qreal size);
    const QColor &color() const { return m_color; }
    void setColor(const QColor &color);

    QImage draw(QSize pixels, qreal scale) const override;

signals:
    void nameChanged();
    void iconSizeChanged();
    void colorChanged();

private:
    QString m_name;
    QColor m_color = Qt::white;
};

} // namespace krtek::ui

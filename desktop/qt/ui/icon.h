// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "drawn-item.h"

#include <QColor>

namespace krtek::ui {

// An icon in one color. The names are those of the files in `assets/icons/material`, and those of
// `assets/icons`, which have "icon-" in front, "spinner", and "positive" and "negative", which have colors
// of their own. It only decorates a text or a button that has a name.
class Icon : public DrawnItem {
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(QString glyph READ glyph WRITE setGlyph NOTIFY glyphChanged FINAL REQUIRED)
    Q_PROPERTY(qreal size READ iconSize WRITE setIconSize NOTIFY iconSizeChanged FINAL)
    Q_PROPERTY(QColor color READ color WRITE setColor NOTIFY colorChanged FINAL)

public:
    explicit Icon(QQuickItem *parent = nullptr);

    const QString &glyph() const { return m_glyph; }
    void setGlyph(const QString &glyph);
    qreal iconSize() const { return implicitWidth(); }
    void setIconSize(qreal size);
    const QColor &color() const { return m_color; }
    void setColor(const QColor &color);

    QImage draw(QSize pixels, qreal scale) const override;

signals:
    void glyphChanged();
    void iconSizeChanged();
    void colorChanged();

private:
    QString m_glyph;
    QColor m_color = Qt::white;
};

} // namespace krtek::ui

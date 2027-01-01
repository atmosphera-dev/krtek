// SPDX-License-Identifier: GPL-3.0-or-later
#include "measure.h"

#include "hearing.h"
#include "plain-text.h"

#include <QAccessible>
#include <QFontMetricsF>
#include <QJsonArray>
#include <QQuickItem>
#include <QTextBlock>
#include <QTextDocument>
#include <QtMath>

using namespace Qt::StringLiterals;

namespace {

double rounded(double value) {
    return std::round(value * 100) / 100;
}

QJsonObject box(const QRectF &rect) {
    return {{u"x"_s, rounded(rect.x())},
            {u"y"_s, rounded(rect.y())},
            {u"width"_s, rounded(rect.width())},
            {u"height"_s, rounded(rect.height())}};
}

QJsonArray color(const QColor &color) {
    return {color.red(), color.green(), color.blue(), rounded(color.alphaF())};
}

double number(const QQuickItem &item, const char *property) {
    return item.property(property).toDouble();
}

// As a browser calls them. Empty for what is no control.
QString roleName(QAccessible::Role role) {
    switch (role) {
    case QAccessible::Button:
        return u"button"_s;
    case QAccessible::CheckBox:
        return u"checkbox"_s;
    case QAccessible::RadioButton:
        return u"radio"_s;
    case QAccessible::Link:
        return u"link"_s;
    case QAccessible::EditableText:
        return u"textbox"_s;
    case QAccessible::ComboBox:
        return u"combobox"_s;
    case QAccessible::ListItem:
        return u"option"_s;
    case QAccessible::PopupMenu:
        return u"menu"_s;
    case QAccessible::MenuItem:
        return u"menuitem"_s;
    case QAccessible::Dialog:
        return u"dialog"_s;
    default:
        return {};
    }
}

double caretTop(const QQuickItem &textEdit, int position) {
    QRectF caret;
    QMetaObject::invokeMethod(const_cast<QQuickItem *>(&textEdit), "positionToRectangle",
                              qReturnArg(caret), position);
    return caret.y();
}

// The letters of a text. A browser rounds the space above and below the baseline.
QRectF lettersOf(const QQuickItem &item, const QFont &font, int lines) {
    const QFontMetricsF metrics(font);
    const double above = qRound(metrics.ascent());
    const double width = number(item, "contentWidth");
    const double space =
        item.width() - number(item, "leftPadding") - number(item, "rightPadding") - width;
    const int alignment = item.property("effectiveHorizontalAlignment").toInt();
    const double before = alignment & Qt::AlignHCenter ? space / 2
                          : alignment & Qt::AlignRight ? space
                                                       : 0;
    double top = item.baselineOffset() - above;
    double lineHeight = number(item, "lineHeight");
    if (item.inherits("QQuickTextEdit")) {
        top = caretTop(item, 0) + metrics.ascent() - above;
        const int end = item.property("length").toInt();
        lineHeight = lines > 1 ? (caretTop(item, end) - caretTop(item, 0)) / (lines - 1) : 0;
    }
    return {number(item, "leftPadding") + before, top, width,
            above + qRound(metrics.descent()) + (lines - 1) * lineHeight};
}

void addText(QJsonObject &entry, const QQuickItem &item, const QString &text, int lines) {
    const auto font = item.property("font").value<QFont>();
    entry.insert("text"_L1, text.simplified());
    entry.insert("textRect"_L1, box(item.mapRectToScene(lettersOf(item, font, lines))));
    entry.insert("lines"_L1, lines);
    entry.insert("font"_L1,
                 QJsonObject{{u"family"_s, font.family()},
                             {u"size"_s, font.pixelSize()},
                             {u"weight"_s, int(font.weight())},
                             {u"color"_s, color(item.property("color").value<QColor>())}});
    if (item.property("truncated").toBool())
        entry.insert("truncated"_L1, true);
}

// The parts of a text from `Tr.now.styled` that are bold, with the weight they have.
QJsonArray boldParts(const QString &marked) {
    QTextDocument document;
    document.setHtml(marked);
    QJsonArray parts;
    for (auto block = document.begin(); block != document.end(); block = block.next()) {
        for (auto it = block.begin(); !it.atEnd(); ++it) {
            const int weight = it.fragment().charFormat().fontWeight();
            if (weight > QFont::Normal)
                parts << QJsonObject{{u"text"_s, it.fragment().text()}, {u"weight"_s, weight}};
        }
    }
    return parts;
}

void addControl(QJsonObject &entry, QAccessibleInterface &control, const QQuickItem &item) {
    entry.insert("kind"_L1, u"control"_s);
    entry.insert("role"_L1, roleName(control.role()));
    entry.insert("name"_L1, control.text(QAccessible::Name));
    if (const auto description = control.text(QAccessible::Description); !description.isEmpty())
        entry.insert("description"_L1, description);
    const auto state = control.state();
    if (state.disabled)
        entry.insert("disabled"_L1, u"true"_s);
    if (state.checkable)
        entry.insert("checked"_L1, state.checked ? u"true"_s : u"false"_s);
    if (item.hasActiveFocus())
        entry.insert("focused"_L1, true);
}

// What an item is by itself, without the items in it. Empty for one that shows nothing.
QJsonObject describe(QQuickItem &item) {
    QJsonObject entry;
    auto *control = QAccessible::queryAccessibleInterface(&item);
    if (control && !roleName(control->role()).isEmpty())
        addControl(entry, *control, item);
    if (item.inherits("QQuickText") && !item.property("text").toString().isEmpty()) {
        krtek::ui::PlainText plain;
        plain.setMarked(item.property("text").toString());
        const bool isPlain = item.property("textFormat").toInt() == int(Qt::PlainText);
        addText(entry, item, isPlain ? plain.marked() : plain.text(),
                std::max(1, item.property("lineCount").toInt()));
        if (!isPlain)
            entry.insert("bold"_L1, boldParts(plain.marked()));
        if (!entry.contains("kind"_L1))
            entry.insert("kind"_L1, u"text"_s);
    } else if (item.inherits("QQuickTextEdit") && entry.contains("kind"_L1)) {
        const QString shown = item.property("text").toString();
        addText(entry, item, shown, item.property("lineCount").toInt());
        entry.insert("value"_L1, shown);
        entry.remove("text"_L1);
        entry.insert("placeholder"_L1, item.property("placeholderText").toString());
    } else if (item.inherits("QQuickTextEdit") && !item.property("text").toString().isEmpty()) {
        addText(entry, item, item.property("text").toString(), item.property("lineCount").toInt());
        entry.insert("kind"_L1, u"text"_s);
    } else if (item.inherits("QQuickTextInput")) {
        const QString shown = item.property("displayText").toString();
        addText(entry, item, shown, 1);
        entry.insert("value"_L1, shown);
        entry.remove("text"_L1);
        entry.insert("placeholder"_L1, item.property("placeholderText").toString());
    } else if (item.inherits("krtek::ui::Icon")) {
        entry.insert("kind"_L1, u"picture"_s);
        entry.insert("source"_L1, item.property("glyph").toString());
        entry.insert("color"_L1, color(item.property("color").value<QColor>()));
    } else if (item.inherits("krtek::ui::DrawnItem") ||
               (item.inherits("QQuickImage") && !item.property("source").toUrl().isEmpty())) {
        entry.insert("kind"_L1, u"picture"_s);
    }
    return entry;
}

void collect(QQuickItem &item, double opacity, QRectF seen, QJsonArray &found) {
    if (!item.isVisible())
        return;
    opacity *= item.opacity();
    if (opacity == 0)
        return;
    const QRectF rect = item.mapRectToScene(QRectF(0, 0, item.width(), item.height()));
    if (auto entry = describe(item); !entry.isEmpty()) {
        entry.insert("rect"_L1, box(rect));
        if (rounded(opacity) < 1)
            entry.insert("opacity"_L1, rounded(opacity));
        if (!rect.intersects(seen))
            entry.insert("seen"_L1, QJsonValue::Null);
        found << entry;
    }
    if (item.clip())
        seen &= rect;
    for (auto *child : item.childItems())
        collect(*child, opacity, seen, found);
}

} // namespace

QJsonObject measure(QQuickWindow &window) {
    QJsonArray elements;
    collect(*window.contentItem(), 1, QRectF(QPointF(), window.size()), elements);
    return {{u"window"_s, QJsonObject{{u"width"_s, window.width()},
                                      {u"height"_s, window.height()},
                                      {u"scale"_s, window.effectiveDevicePixelRatio()}}},
            {u"unheard"_s, QJsonArray::fromStringList(unheardTexts(window))},
            {u"twice"_s, QJsonArray::fromStringList(textsHeardTwice(window))},
            {u"elements"_s, elements}};
}

// SPDX-License-Identifier: GPL-3.0-or-later
#include "hearing.h"

#include "plain-text.h"

#include <QAccessible>
#include <QHash>
#include <QQuickItem>
#include <QQuickWindow>

#include <algorithm>
#include <optional>

using namespace Qt::StringLiterals;

namespace {

// What is told about an item.
struct Told {
    QAccessible::Role role = QAccessible::NoRole;
    QString name;
    QString description;
    QString value;

    bool says(const QString &text) const {
        return saysWords(name + u'\n' + description + u'\n' + value, text);
    }
    bool isControl() const {
        switch (role) {
        case QAccessible::Button:
        case QAccessible::CheckBox:
        case QAccessible::RadioButton:
        case QAccessible::Link:
        case QAccessible::EditableText:
        case QAccessible::ComboBox:
        case QAccessible::ListItem:
        case QAccessible::MenuItem:
        case QAccessible::Notification:
            return true;
        default:
            return false;
        }
    }
};

using Tree = QHash<const QQuickItem *, Told>;

// The tree as the bridge to the screen readers walks it.
void walk(QAccessibleInterface *node, Tree &tree) {
    if (!node || !node->isValid())
        return;
    const auto said = [node](QAccessible::Text kind) { return node->text(kind).simplified(); };
    if (const auto *item = qobject_cast<QQuickItem *>(node->object()))
        tree.insert(item, {node->role(), said(QAccessible::Name), said(QAccessible::Description),
                           said(QAccessible::Value)});
    for (int i = 0; i < node->childCount(); ++i)
        walk(node->child(i), tree);
}

QString shownText(const QQuickItem &item) {
    if (item.inherits("QQuickTextInput"))
        return item.property("displayText").toString().simplified();
    const QString text = item.property("text").toString();
    if (item.inherits("QQuickTextEdit"))
        return text.simplified();
    if (!item.inherits("QQuickText"))
        return {};
    if (item.property("textFormat").toInt() == int(Qt::PlainText))
        return text.simplified();
    krtek::ui::PlainText plain;
    plain.setMarked(text);
    return plain.text().simplified();
}

template <typename Use> void eachShownText(const QQuickItem &item, const Use &use) {
    if (!item.isVisible() || item.opacity() == 0)
        return;
    if (const QString text = shownText(item); !text.isEmpty())
        use(item, text);
    for (const auto *child : item.childItems())
        eachShownText(*child, use);
}

// Whether something in it says the text. Nothing if there is nothing to hear in it.
std::optional<bool> saysInside(const QQuickItem &item, const QString &text, const Tree &tree) {
    std::optional<bool> says;
    if (const auto told = tree.constFind(&item); told != tree.cend())
        says = told->says(text);
    for (const auto *child : item.childItems()) {
        if (says.value_or(false))
            break;
        if (child->isVisible())
            says = std::max(says, saysInside(*child, text, tree));
    }
    return says;
}

// By the text itself or what it is in. Or as the name of the field beside a label: that is in the nearest thing
// around both that has something to hear in it, or in the next one if there is a button in between.
bool isHeard(const QQuickItem &item, const QString &text, const Tree &tree) {
    int around = 0;
    for (const auto *each = &item; each; each = each->parentItem()) {
        if (const auto told = tree.constFind(each); told != tree.cend() && told->says(text))
            return true;
        if (around >= 2)
            continue;
        if (const auto says = saysInside(*each, text, tree)) {
            if (*says)
                return true;
            ++around;
        }
    }
    return false;
}

bool hasLetters(const QString &text) {
    return std::ranges::any_of(text, [](QChar sign) { return sign.isLetterOrNumber(); });
}

Tree treeOf(QQuickWindow &window) {
    Tree tree;
    walk(QAccessible::queryAccessibleInterface(&window), tree);
    return tree;
}

} // namespace

bool saysWords(const QString &said, const QString &words) {
    const auto isInWord = [&](qsizetype outside, QChar inside) {
        return inside.isLetterOrNumber() && outside >= 0 && outside < said.size() &&
               said[outside].isLetterOrNumber();
    };
    if (words.isEmpty())
        return true;
    for (qsizetype at = 0; (at = said.indexOf(words, at, Qt::CaseInsensitive)) >= 0; ++at) {
        if (!isInWord(at - 1, words.front()) && !isInWord(at + words.size(), words.back()))
            return true;
    }
    return false;
}

QStringList unheardTexts(QQuickWindow &window) {
    const Tree tree = treeOf(window);
    QStringList unheard;
    eachShownText(*window.contentItem(), [&](const QQuickItem &item, const QString &text) {
        // The hidden digits of a number are not worth hearing.
        const QString said = QString(text).remove(u'\u2022').simplified();
        if (hasLetters(said) && !isHeard(item, said, tree))
            unheard << text;
    });
    return unheard;
}

QStringList textsHeardTwice(QQuickWindow &window) {
    const Tree tree = treeOf(window);
    QStringList twice;
    eachShownText(*window.contentItem(), [&](const QQuickItem &item, const QString &text) {
        const auto self = tree.constFind(&item);
        // A control tells its own text, and a heading is what somebody jumps to.
        if (self == tree.cend() || self->role != QAccessible::StaticText)
            return;
        for (const auto *around = item.parentItem(); around; around = around->parentItem()) {
            if (const auto told = tree.constFind(around);
                told != tree.cend() && told->isControl() && told->says(text))
                twice << text;
        }
        // Beside it, in the same row or column.
        const auto beside =
            item.parentItem() ? item.parentItem()->childItems() : QList<QQuickItem *>();
        for (const auto *other : beside) {
            if (const auto told = tree.constFind(other);
                other != &item && other->isVisible() && told != tree.cend() && told->isControl() &&
                (told->name == text || told->description == text))
                twice << text;
        }
    });
    return twice;
}

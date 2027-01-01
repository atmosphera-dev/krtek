// SPDX-License-Identifier: GPL-3.0-or-later
#include "network-app.h"

#include <QMetaProperty>
#include <QSignalSpy>

using namespace Qt::StringLiterals;
using namespace krtek;

namespace {

constexpr int patience = 20'000;

QString nameOf(QAccessibleInterface &control) {
    return control.text(control.state().passwordEdit ? QAccessible::Description
                                                     : QAccessible::Name);
}

bool isControl(QAccessible::Role role) {
    return role != QAccessible::Grouping && role != QAccessible::StaticText &&
           role != QAccessible::Heading && role != QAccessible::Dialog && role != QAccessible::Pane;
}

void collect(QQuickItem &from, QList<QQuickItem *> &found) {
    for (auto *child : from.childItems()) {
        if (!child->isVisible())
            continue;
        found << child;
        collect(*child, found);
    }
}

QList<QQuickItem *> shownIn(QQuickItem *root) {
    QList<QQuickItem *> found;
    if (root)
        collect(*root, found);
    return found;
}

// In the order in which one reads: from top to bottom, then from left to right.
QList<QQuickItem *> controlsIn(QQuickItem *root, const QString &name) {
    QList<QQuickItem *> found;
    for (auto *item : shownIn(root)) {
        auto *control = QAccessible::queryAccessibleInterface(item);
        if (control && isControl(control->role()) && nameOf(*control) == name)
            found << item;
    }
    return found;
}

QRectF placeOf(const QQuickItem &item) {
    return item.mapRectToScene(QRectF({}, item.size()));
}

QString textIn(QQuickItem *root) {
    QStringList texts;
    for (const auto *item : shownIn(root)) {
        if (item->inherits("QQuickText") || item->inherits("QQuickTextEdit"))
            texts << item->property("text").toString();
    }
    texts.removeAll(QString());
    return texts.join(u'\n');
}

QQuickItem *ancestor(QQuickItem *item, const QString &type) {
    while (item && !QString::fromLatin1(item->metaObject()->className()).startsWith(type))
        item = item->parentItem();
    return item;
}

} // namespace

QJsonObject changed(QJsonObject object, const QJsonObject &changes) {
    for (auto it = changes.begin(); it != changes.end(); ++it) {
        if (it.value().isNull())
            object.remove(it.key());
        else
            object.insert(it.key(), it.value());
    }
    return object;
}

NetworkApp::NetworkApp(const QString &scene) : NetworkApp(Options{.scene = scene}) {}

NetworkApp::NetworkApp(const Options &options) : AppForTests(options) {
    const auto knowsTheService = [this] {
        using enum networks::Supported;
        const auto &support = session.service.networks().support;
        return support.importTunnel != Unknown && support.deleteTunnel != Unknown &&
               support.ping != Unknown && support.dnsCheck != Unknown;
    };
    if (!QTest::qWaitFor(knowsTheService, patience))
        qFatal("The app doesn't know what the service can do");
    service.takeCalls();
}

void NetworkApp::open(const QStringList &names) {
    for (const auto &name : names) {
        const auto before = route();
        auto *item = control(name);
        scrollTo(item);
        click(item);
        if (!QTest::qWaitFor([&] { return route() != before && items(u"Page"_s).size() == 1; },
                             patience))
            qFatal("%ls opens no page", qUtf16Printable(name));
    }
}

void NetworkApp::open(Route page) {
    session.navigation.push(page);
    if (!QTest::qWaitFor([&] { return route() == page && items(u"Page"_s).size() == 1; }, patience))
        qFatal("The page does not open");
    window.grabWindow();
}

QList<QQuickItem *> NetworkApp::options() {
    window.grabWindow();
    QList<QQuickItem *> found;
    for (auto *item : shownIn(window.contentItem())) {
        auto *control = QAccessible::queryAccessibleInterface(item);
        if (control && control->role() == QAccessible::ListItem && control->state().selectable)
            found << item;
    }
    return found;
}

void NetworkApp::choose(const QString &option) {
    for (auto *item : options()) {
        if (QAccessible::queryAccessibleInterface(item)->text(QAccessible::Name) == option)
            return click(item);
    }
    qFatal("There is no %ls to choose", qUtf16Printable(option));
}

QQuickItem *NetworkApp::page() {
    window.grabWindow();
    return items(u"Page"_s).last();
}

QQuickItem *NetworkApp::dialog() {
    window.grabWindow();
    for (auto *item : shownIn(window.contentItem())) {
        auto *control = QAccessible::queryAccessibleInterface(item);
        // Qt has one around each of ours.
        if (control && control->role() == QAccessible::Dialog && item->inherits("QQuickFocusScope"))
            return item;
    }
    return nullptr;
}

QQuickItem *NetworkApp::onPage(const QString &name, int number) {
    QList<QQuickItem *> found;
    if (!QTest::qWaitFor(
            [&] {
                found = controlsIn(page(), name);
                return found.size() >= number;
            },
            patience))
        qFatal("There is no %ls number %d on the page:\n%ls", qUtf16Printable(name), number,
               qUtf16Printable(pageText()));
    return found.at(number - 1);
}

void NetworkApp::scrollTo(QQuickItem *item) {
    if (auto *area = ancestor(item, u"ScrollArea"_s)) {
        QMetaObject::invokeMethod(area, "show", item);
        window.grabWindow();
    }
}

QQuickItem *NetworkApp::scrollArea() {
    return page()->property("scrollArea").value<QQuickItem *>();
}

void NetworkApp::scroll(qreal contentY) {
    scrollArea()->setProperty("contentY", contentY);
    window.grabWindow();
}

qreal NetworkApp::scrolled() {
    return scrollArea()->property("contentY").toReal();
}

qreal NetworkApp::emptyEnd() {
    auto *area = scrollArea();
    qreal last = 0;
    for (const auto *item : shownIn(area)) {
        const bool isText =
            item->inherits("QQuickText") && !item->property("text").toString().isEmpty();
        if (isText || item->inherits("QQuickAbstractButton"))
            last = qMax(last, item->mapRectToItem(area, item->boundingRect()).bottom());
    }
    return area->property("contentHeight").toReal() - scrolled() - last;
}

void NetworkApp::scrollToText(const QString &text) {
    auto *area = scrollArea();
    for (const auto *item : shownIn(page())) {
        if (!item->inherits("QQuickText") || !item->property("text").toString().startsWith(text))
            continue;
        const qreal middle = item->mapRectToItem(area, item->boundingRect()).center().y();
        const qreal last = area->property("contentHeight").toReal() - area->height();
        return scroll(qBound(0.0, scrolled() + middle - area->height() / 2, last));
    }
    qFatal("%ls is not on the page", qUtf16Printable(text));
}

bool NetworkApp::scrollOn() {
    const auto *area = scrollArea();
    const qreal before = area->property("contentY").toReal();
    const qreal last = area->property("contentHeight").toReal() - area->height();
    const qreal next = qMin(before + qRound(area->height() * 0.85), last);
    if (next < before + 1)
        return false;
    scroll(next);
    return true;
}

void NetworkApp::push(const QString &name, int number) {
    auto *item = onPage(name, number);
    scrollTo(item);
    click(item);
}

void NetworkApp::enter(const QString &field, const QString &text, int number) {
    push(field, number);
    press(Qt::Key_A, Qt::ControlModifier);
    press(Qt::Key_Delete);
    // One letter at a time as from a keyboard, and Enter for the end of a line.
    for (const QChar character : text) {
        if (character == u'\n')
            press(Qt::Key_Return);
        else
            QTest::sendKeyEvent(QTest::Click, &window, Qt::Key_unknown, QString(character),
                                Qt::NoModifier);
    }
}

QString NetworkApp::valueOf(const QString &field, int number) {
    return onPage(field, number)->property("text").toString();
}

bool NetworkApp::isOn(const QString &name) {
    return QAccessible::queryAccessibleInterface(onPage(name))->state().checked;
}

QString NetworkApp::dialogText() {
    return textIn(dialog());
}

void NetworkApp::answer(const QString &button) {
    QList<QQuickItem *> found;
    if (!QTest::qWaitFor([&] { return !(found = controlsIn(dialog(), button)).isEmpty(); },
                         patience))
        qFatal("There is no dialog with %ls", qUtf16Printable(button));
    click(found.first());
}

QString NetworkApp::pageText() {
    return textIn(page());
}

QString NetworkApp::errorText() {
    for (auto *item : shownIn(page())) {
        auto *control = QAccessible::queryAccessibleInterface(item);
        if (control && control->role() == QAccessible::AlertMessage)
            return control->text(QAccessible::Name);
    }
    return {};
}

bool NetworkApp::tabTo(const QString &name) {
    for (int presses = 0; presses < 60; ++presses) {
        if (focusName() == name)
            return true;
        press(Qt::Key_Tab);
    }
    return false;
}

void NetworkApp::changePolicy(const QJsonObject &change) {
    QSignalSpy changed(&session.policySaver, &app::PolicySaver::policyChanged);
    service.control(u"change_settings"_s,
                    {{u"value"_s, QJsonObject{{u"local_network_access"_s, change}}}});
    if (!changed.wait(patience))
        qFatal("The change does not arrive");
}

void NetworkApp::sendStatus(const QString &kind, QJsonObject status) {
    QSignalSpy changed(&session.service, &service::ServiceState::networksChanged);
    status.insert(u"revision"_s, ++m_revision);
    service.control(u"event"_s, {{u"value"_s, QJsonObject{{kind, status}}}});
    if (changed.isEmpty() && !changed.wait(patience))
        qFatal("The status does not arrive");
}

QQuickItem *NetworkApp::part(const QString &objectName) {
    QList<QQuickItem *> items{page()};
    while (!items.isEmpty()) {
        auto *item = items.takeFirst();
        if (item->objectName() == objectName)
            return item;
        items << item->childItems();
    }
    qFatal("There is no %ls on the page", qUtf16Printable(objectName));
}

QList<QRectF> NetworkApp::positions() {
    window.grabWindow();
    QList<QRectF> places;
    for (const auto *type : {"BaseButton", "FieldInput", "MultilineField"}) {
        for (const auto *item : items(QString::fromLatin1(type)))
            places << placeOf(*item);
    }
    return places;
}

QStringList NetworkApp::stickingOut() {
    QStringList found;
    const qreal end = window.width() + 0.5;
    for (const auto *item : shownIn(page())) {
        if (placeOf(*item).right() > end)
            found << QString::fromLatin1(item->metaObject()->className()) +
                         item->property("text").toString();
    }
    return found;
}

QStringList NetworkApp::objectsWith(const QString &text) {
    // What a page is made of belongs to its items, and not to the window.
    QSet<QObject *> objects;
    for (auto *item : shownIn(window.contentItem())) {
        objects << item;
        for (auto *child : item->findChildren<QObject *>())
            objects << child;
    }
    QStringList found;
    for (const auto *object : std::as_const(objects)) {
        const auto *type = object->metaObject();
        for (int i = 0; i < type->propertyCount(); ++i) {
            const auto property = type->property(i);
            const int kind = property.metaType().id();
            if (kind != QMetaType::QString && kind != QMetaType::QStringList &&
                kind != QMetaType::QVariant && kind != qMetaTypeId<QJSValue>())
                continue;
            const QVariant value = property.read(object);
            const QString shown = value.canConvert<QStringList>() ? value.toStringList().join(u'\n')
                                                                  : value.toString();
            if (shown.contains(text))
                found << QString::fromLatin1(type->className()) + u'.' +
                             QString::fromLatin1(property.name());
        }
    }
    return found;
}

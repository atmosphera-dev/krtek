// SPDX-License-Identifier: GPL-3.0-or-later
// A screen reader goes through all elements of the window. With a link in a line that isn't there, because the
// text is cut before it, that ended the app inside of Qt.
#include <QAccessible>
#include <QQmlComponent>
#include <QQmlEngine>
#include <QQuickItem>
#include <QQuickWindow>
#include <QTest>

using namespace Qt::StringLiterals;

namespace {

QStringList linksIn(QAccessibleInterface *element) {
    QStringList links;
    if (element->role() == QAccessible::Link)
        links << element->text(QAccessible::Name);
    for (int i = 0; i < element->childCount(); ++i)
        links << linksIn(element->child(i));
    return links;
}

} // namespace

class CutLinkTest : public QObject {
    Q_OBJECT

private slots:
    void isOneElementWithAllOfTheText_data() {
        QTest::addColumn<QString>("place");
        QTest::newRow("all lines") << u"width: 300"_s;
        QTest::newRow("cut in the first line") << u"width: 60; maximumLineCount: 1"_s;
        QTest::newRow("cut in the second line") << u"width: 60; maximumLineCount: 2"_s;
        QTest::newRow("no width") << u"width: 0"_s;
        QTest::newRow("no height") << u"width: 60; height: 0"_s;
    }
    void isOneElementWithAllOfTheText() {
        QFETCH(const QString, place);
        QAccessible::setActive(true);
        QQmlEngine engine;
        QQmlComponent component(&engine);
        component.setData("import QtQuick\nimport Krtek.Ui\nMarkedText { elide: Text.ElideRight; "
                          "text: 'To go on again after that, <a href=\"a\">click here</a>'; " +
                              place.toUtf8() + " }",
                          {});
        QQuickWindow window;
        const std::unique_ptr<QObject> object(component.create());
        auto *item = qobject_cast<QQuickItem *>(object.get());
        QVERIFY2(item, qPrintable(component.errorString()));
        item->setParentItem(window.contentItem());
        window.show();
        QVERIFY(QTest::qWaitForWindowExposed(&window));
        const QStringList whole{u"To go on again after that, click here"_s};
        QCOMPARE(linksIn(QAccessible::queryAccessibleInterface(&window)), whole);
        // Then its place is gone.
        item->setWidth(0);
        QCOMPARE(linksIn(QAccessible::queryAccessibleInterface(&window)), whole);
    }
};

QTEST_MAIN(CutLinkTest)
#include "tst_cut-link.moc"

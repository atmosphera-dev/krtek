// SPDX-License-Identifier: GPL-3.0-or-later
// What a screen reader does with something that is on or off.
#include <QAccessible>
#include <QQmlComponent>
#include <QQmlEngine>
#include <QQuickItem>
#include <QQuickWindow>
#include <QSignalSpy>
#include <QTest>

using namespace Qt::StringLiterals;

class ToggleActionTest : public QObject {
    Q_OBJECT

private slots:
    void asksOnceForTheOtherState_data() {
        QTest::addColumn<QString>("control");
        QTest::newRow("Checkbox") << u"Checkbox { text: 'Name'; on: false }"_s;
        QTest::newRow("SwitchRow") << u"SwitchRow { title: 'Name'; on: false }"_s;
        QTest::newRow("CheckOptionRow") << u"CheckOptionRow { text: 'Name'; on: false }"_s;
    }
    void asksOnceForTheOtherState() {
        QFETCH(QString, control);
        QAccessible::setActive(true);
        QQmlEngine engine;
        QQmlComponent component(&engine);
        component.setData("import Krtek.Ui\n" + control.toUtf8(), {});
        QQuickWindow window;
        const std::unique_ptr<QObject> object(component.create());
        auto *item = qobject_cast<QQuickItem *>(object.get());
        QVERIFY2(item, qPrintable(component.errorString()));
        item->setParentItem(window.contentItem());
        window.show();
        const QSignalSpy asked(item, SIGNAL(changeRequested(bool)));
        auto *actions = QAccessible::queryAccessibleInterface(item)->actionInterface();
        int count = 0;
        for (const auto &action : {QAccessibleActionInterface::toggleAction(),
                                   QAccessibleActionInterface::pressAction()}) {
            QVERIFY2(actions->actionNames().contains(action), qPrintable(action));
            actions->doAction(action);
            QCOMPARE(asked.size(), ++count);
            QCOMPARE(asked.last()[0].toBool(), true);
            QCOMPARE(item->property("on").toBool(), false);
        }
    }

    void choosesOneOfSeveral() {
        QAccessible::setActive(true);
        QQmlEngine engine;
        QQmlComponent component(&engine);
        component.setData("import Krtek.Ui\n"
                          "ChoiceGroup { value: 'a'; label: 'Name'; choices: [\n"
                          "    { value: 'a', title: 'First' }, { value: 'b', title: 'Second' }] }",
                          {});
        QQuickWindow window;
        const std::unique_ptr<QObject> object(component.create());
        auto *item = qobject_cast<QQuickItem *>(object.get());
        QVERIFY2(item, qPrintable(component.errorString()));
        item->setParentItem(window.contentItem());
        window.show();
        const QSignalSpy chosen(item, SIGNAL(chosen(QVariant)));
        QObject *second = nullptr;
        for (auto *row : allItems(item)) {
            if (row->property("text") == u"Second"_s && row->inherits("QQuickAbstractButton"))
                second = row;
        }
        QVERIFY(second);
        QAccessible::queryAccessibleInterface(second)->actionInterface()->doAction(
            QAccessibleActionInterface::toggleAction());
        QCOMPARE(chosen.size(), 1);
        QCOMPARE(chosen[0][0].toString(), u"b"_s);
    }

private:
    static QList<QQuickItem *> allItems(QQuickItem *from) {
        QList<QQuickItem *> found;
        for (auto *child : from->childItems())
            found << child << allItems(child);
        return found;
    }
};

QTEST_MAIN(ToggleActionTest)
#include "tst_toggle-action.moc"

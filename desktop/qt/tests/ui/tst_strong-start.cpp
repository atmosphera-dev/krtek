// SPDX-License-Identifier: GPL-3.0-or-later
#include "strong-start.h"

#include <QQmlComponent>
#include <QQmlEngine>
#include <QQuickItem>
#include <QTest>
#include <QTextBlock>
#include <QTextLayout>

using namespace Qt::StringLiterals;
using namespace krtek::ui;

class StrongStartTest : public QObject {
    Q_OBJECT

    // How much of the first line is bolder.
    static int strongLength(QTextDocument &document) {
        QCoreApplication::processEvents();
        int length = 0;
        for (const auto &range : document.firstBlock().layout()->formats())
            length += range.format.fontWeight() == QFont::DemiBold ? range.length : 0;
        return length;
    }

private slots:
    void keepsTheTextAsItIs() {
        QQmlEngine engine;
        QQmlComponent component(&engine);
        component.setData("import QtQuick\nTextEdit { text: 'One. Two & <three>.' }", {});
        const std::unique_ptr<QObject> edit(component.create());
        QVERIFY2(edit, qPrintable(component.errorString()));
        auto *text = edit->property("textDocument").value<QQuickTextDocument *>();
        StrongStart start;
        start.setOf(text);
        QCOMPARE(strongLength(*text->textDocument()), 0);
        start.setLength(5);
        QCOMPARE(strongLength(*text->textDocument()), 5);
        QCOMPARE(edit->property("text").toString(), u"One. Two & <three>."_s);
        // Another language, whose first sentence is all there is.
        edit->setProperty("text", u"Eins"_s);
        start.setLength(40);
        QCOMPARE(strongLength(*text->textDocument()), 4);
        start.setOf(nullptr);
        QCOMPARE(strongLength(*text->textDocument()), 0);
    }
};

QTEST_MAIN(StrongStartTest)
#include "tst_strong-start.moc"

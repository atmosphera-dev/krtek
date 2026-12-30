// SPDX-License-Identifier: GPL-3.0-or-later
#include "catalog.h"
#include "field-rows.h"
#include "fonts.h"
#include "tr.h"

#include <QAccessible>
#include <QClipboard>
#include <QGuiApplication>
#include <QQmlContext>
#include <QQmlEngine>
#include <QtQuickTest>

// Lets a test choose the language, as `languages.choose("pl")`.
class Languages : public QObject {
    Q_OBJECT

public:
    const krtek::Catalog &catalog() const { return m_catalog; }
    Q_INVOKABLE void choose(const QString &language) { m_catalog.setLanguage(language); }

private:
    krtek::Catalog m_catalog;
};

// What tests of the controls need from C++, as `helper`.
class Helper : public QObject {
    Q_OBJECT

public:
    Q_INVOKABLE void copy(const QString &text) { QGuiApplication::clipboard()->setText(text); }
    // Template controls supply their default role through the accessible interface.
    Q_INVOKABLE int role(QObject *item) {
        const auto *control = QAccessible::queryAccessibleInterface(item);
        return control ? control->role() : QAccessible::NoRole;
    }
    // A list of ranges in which "bad" is a problem.
    Q_INVOKABLE krtek::FieldRows *ranges(const QStringList &texts) {
        auto *rows = new krtek::FieldRows;
        rows->setSplit(krtek::splitRanges);
        rows->setDescribe([](const QString &text) {
            return krtek::FieldNote{text == u"bad" ? QStringLiteral("Not a range") : QString(),
                                    text.startsWith(u"10.") ? QStringLiteral("A private range")
                                                            : QString()};
        });
        rows->setTexts(texts);
        return rows;
    }
};

class Setup : public QObject {
    Q_OBJECT

public slots:
    void applicationAvailable() { krtek::ui::installFonts(); }
    void qmlEngineAvailable(QQmlEngine *engine) {
        engine->singletonInstance<krtek::ui::Tr *>("Krtek.Ui", "Tr")
            ->setCatalog(&m_languages.catalog());
        engine->rootContext()->setContextProperty(QStringLiteral("languages"), &m_languages);
        engine->rootContext()->setContextProperty(QStringLiteral("helper"), &m_helper);
    }

private:
    Languages m_languages;
    Helper m_helper;
};

QUICK_TEST_MAIN_WITH_SETUP(ui, Setup)
#include "main.moc"

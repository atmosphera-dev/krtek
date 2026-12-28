// SPDX-License-Identifier: GPL-3.0-or-later
#include "catalog.h"
#include "fonts.h"
#include "tr.h"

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

class Setup : public QObject {
    Q_OBJECT

public slots:
    void applicationAvailable() { krtek::ui::installFonts(); }
    void qmlEngineAvailable(QQmlEngine *engine) {
        engine->singletonInstance<krtek::ui::Tr *>("Krtek.Ui", "Tr")
            ->setCatalog(&m_languages.catalog());
        engine->rootContext()->setContextProperty(QStringLiteral("languages"), &m_languages);
    }

private:
    Languages m_languages;
};

QUICK_TEST_MAIN_WITH_SETUP(ui, Setup)
#include "main.moc"

// SPDX-License-Identifier: GPL-3.0-or-later
#include "catalog.h"

#include <QDir>
#include <QSignalSpy>
#include <QTest>

using namespace Qt::StringLiterals;
using krtek::Catalog;
using krtek::chooseLanguage;
using krtek::ChosenLanguage;
using krtek::translatable;
using krtek::translatablePlural;

namespace {

const QString folder = u":/krtek/locales"_s;

QStringList folders() {
    return QDir(folder).entryList(QDir::Dirs);
}

} // namespace

class CatalogTest : public QObject {
    Q_OBJECT

private slots:
    void hasAllLanguages() {
        QCOMPARE(folders().size(), 22);
        QCOMPARE(krtek::languages().size(), 21);
        for (const auto &language : krtek::languages())
            QVERIFY2(language.code == u"en" || folders().contains(language.code),
                     qPrintable(language.code));
    }

    void readsEveryFile_data() {
        QTest::addColumn<QString>("language");
        for (const auto &language : folders())
            QTest::newRow(qPrintable(language)) << language;
    }

    void readsEveryFile() {
        QFETCH(QString, language);
        for (const auto &[name, count] :
             {std::pair{u"messages"_s, 900}, {u"relay-locations"_s, 170}, {u"krtek"_s, 50}}) {
            QFile file(folder + u'/' + language + u'/' + name + u".po"_s);
            QVERIFY(file.open(QIODevice::ReadOnly));
            QString error;
            const auto parsed = krtek::CatalogFile::parse(file.readAll(), &error);
            QVERIFY2(parsed, qPrintable(error));
            QCOMPARE_GE(parsed->size(), count);
        }

        Catalog catalog;
        catalog.setLanguage(language);
        QCOMPARE(catalog.language(), language);
        QVERIFY(catalog.text(translatable("", "Cancel")) != u"Cancel");
        QVERIFY(!catalog.plural(translatablePlural("", "1 day", "%d days"), 5).contains(u'%'));
        // From the app's own file.
        QVERIFY(catalog.text(translatable("", "Copied")) != u"Copied");
    }

    // The words and the rule for plurals both come from the app's own file.
    void usesTheAppsOwnFile() {
        constexpr auto sent = translatablePlural(
            "tools-feature", "%(count)d more sent while the network changed, not counted",
            "%(count)d more sent while the network changed, not counted");
        const auto text = [&sent](const Catalog &catalog, int count) {
            return catalog.plural(sent, count, {{u"count"_s, count}});
        };
        Catalog catalog;
        QCOMPARE(catalog.text(translatable("", "Copied")), u"Copied"_s);
        QCOMPARE(text(catalog, 2), u"2 more sent while the network changed, not counted"_s);
        catalog.setLanguage(u"pl"_s);
        QCOMPARE(catalog.text(translatable("", "Copied")), u"Skopiowano"_s);
        QCOMPARE(text(catalog, 1), u"Jeszcze 1 wysłany podczas zmiany sieci, niewliczony"_s);
        QCOMPARE(text(catalog, 3), u"Jeszcze 3 wysłane podczas zmiany sieci, niewliczone"_s);
        QCOMPARE(text(catalog, 5), u"Jeszcze 5 wysłanych podczas zmiany sieci, niewliczonych"_s);
        catalog.setLanguage(u"ja"_s);
        QCOMPARE(catalog.text(translatable("", "Copied")), u"コピー済み"_s);
        catalog.setLanguage(u"en"_s);
        QCOMPARE(catalog.text(translatable("", "Copied")), u"Copied"_s);
    }

    void changesTheLanguageWhileRunning() {
        Catalog catalog;
        QSignalSpy changes(&catalog, &Catalog::languageChanged);
        constexpr auto cancel = translatable("", "Cancel");
        constexpr auto days = translatablePlural("", "1 day", "%d days");
        QCOMPARE(catalog.text(cancel), u"Cancel"_s);
        QCOMPARE(catalog.plural(days, 1), u"1 day"_s);
        QCOMPARE(catalog.plural(days, 2), u"2 days"_s);
        QCOMPARE(catalog.location(u"Sweden"_s), u"Sweden"_s);

        catalog.setLanguage(u"pl"_s);
        QCOMPARE(changes.count(), 1);
        QCOMPARE(catalog.text(cancel), u"Anuluj"_s);
        QCOMPARE(catalog.plural(days, 2), u"2 dni"_s);
        QCOMPARE(catalog.location(u"Sweden"_s), u"Szwecja"_s);
        QCOMPARE(catalog.locale().language(), QLocale::Polish);
        catalog.setLanguage(u"pl"_s);
        QCOMPARE(changes.count(), 1);

        catalog.setLanguage(u"en"_s);
        QCOMPARE(changes.count(), 2);
        QCOMPARE(catalog.text(cancel), u"Cancel"_s);
        QCOMPARE(catalog.location(u"Sweden"_s), u"Sweden"_s);
    }

    void showsEnglishForWhatIsMissing() {
        Catalog catalog;
        catalog.setLanguage(u"de"_s);
        QCOMPARE(catalog.text(translatable("no-context", "Not there %(x)s"), {{u"x"_s, 1}}),
                 u"Not there 1"_s);
        QCOMPARE(catalog.plural(translatablePlural("no-context", "%(count)d x", "%(count)d y"), 2,
                                {{u"count"_s, 2}}),
                 u"2 y"_s);
        QCOMPARE(catalog.styled(translatable("no-context", "<b>x</b> & y")), u"<b>x</b> &amp; y"_s);
        QCOMPARE(catalog.location(u"Atlantis"_s), u"Atlantis"_s);
    }

    void choosesALanguage_data() {
        QTest::addColumn<QString>("preferred");
        QTest::addColumn<QStringList>("system");
        QTest::addColumn<QString>("code");
        QTest::addColumn<QString>("locale");
        const QString system = u"system"_s;
        QTest::newRow("exact") << u"zh-TW"_s << QStringList() << u"zh-TW"_s << u"zh-TW"_s;
        QTest::newRow("without the country")
            << u"pt-BR"_s << QStringList() << u"pt"_s << u"pt-BR"_s;
        QTest::newRow("unknown") << u"xx"_s << QStringList() << u"en"_s << u"xx"_s;
        QTest::newRow("system") << system << QStringList{u"de-AT"_s, u"de"_s} << u"de"_s
                                << u"de-AT"_s;
        QTest::newRow("second language of the system")
            << system << QStringList{u"hu-HU"_s, u"hu"_s, u"sv-SE"_s} << u"sv"_s << u"sv-SE"_s;
        QTest::newRow("English counts as translated")
            << system << QStringList{u"en-GB"_s, u"de-DE"_s} << u"en"_s << u"en-GB"_s;
        QTest::newRow("no language of the system is translated")
            << system << QStringList{u"hu-HU"_s, u"hu"_s} << u"en"_s << u"hu-HU"_s;
        QTest::newRow("no system language") << system << QStringList() << u"en"_s << u"en"_s;
        QTest::newRow("system without a language")
            << system << QStringList{u"C"_s} << u"en"_s << u"en"_s;
        QTest::newRow("Norwegian") << system << QStringList{u"no"_s} << u"nb"_s << u"no"_s;
        QTest::newRow("Hong Kong")
            << system << QStringList{u"zh-Hant-HK"_s} << u"zh-TW"_s << u"zh-Hant-HK"_s;
        QTest::newRow("Macao") << system << QStringList{u"zh-MO"_s} << u"zh-TW"_s << u"zh-MO"_s;
        QTest::newRow("Singapore") << system << QStringList{u"zh-SG"_s} << u"zh-CN"_s << u"zh-SG"_s;
        QTest::newRow("simplified")
            << system << QStringList{u"zh-Hans-HK"_s} << u"zh-CN"_s << u"zh-Hans-HK"_s;
    }

    void choosesALanguage() {
        QFETCH(QString, preferred);
        QFETCH(QStringList, system);
        QFETCH(QString, code);
        QFETCH(QString, locale);
        const auto chosen = chooseLanguage(preferred, system, folders());
        QCOMPARE(chosen.code, code);
        QCOMPARE(chosen.locale, locale);
    }

    void followsTheSystem() {
        qputenv("LC_ALL", "pl_PL.UTF-8");
        Catalog catalog;
        catalog.setLanguage(u"system"_s);
        QCOMPARE(catalog.language(), u"pl"_s);
        qputenv("LC_ALL", "C.UTF-8");
    }
};

QTEST_GUILESS_MAIN(CatalogTest)
#include "tst_catalog.moc"

// SPDX-License-Identifier: GPL-3.0-or-later
#include "catalog-file.h"

#include <QTest>

using namespace Qt::StringLiterals;
using krtek::CatalogFile;

namespace {

const QByteArray header = R"(msgid ""
msgstr ""
"Content-Type: text/plain; charset=UTF-8\n"
"Plural-Forms: nplurals=3; plural=n;\n"

)";

std::optional<CatalogFile> parse(const QByteArray &contents) {
    QString error;
    return CatalogFile::parse(contents, &error);
}

} // namespace

class CatalogFileTest : public QObject {
    Q_OBJECT

private slots:
    void readsTexts() {
        // moc can't read a raw text with lines that start with "#".
        const auto file =
            parse(header + "#. A note\n"
                           "#: a/file.ts:1\n"
                           "msgid \"Cancel\"\n"
                           "msgstr \"Anuluj\"\n"
                           "msgctxt \"home-view\"\n"
                           "msgid \"Cancel\"\n"
                           "msgstr \"Przerwij\"\n"
                           "\n"
                           "# Written over several lines, with signs that need a backslash.\n"
                           "msgid \"\"\n"
                           "\"Line\\n\"\n"
                           "\"\\\"two\\\" \\\\ \\t.\"\n"
                           "msgstr \"\"\n"
                           "\"Linia\\n\"\n"
                           "\"\\\"dwa\\\" \\\\ \\t.\"\n"
                           "\n"
                           "#~ msgid \"Gone\"\n"
                           "#~ msgstr \"Nie ma\"\n");
        QVERIFY(file);
        QCOMPARE(file->size(), 3);
        QCOMPARE(file->translations({}, u"Cancel"_s), QStringList{u"Anuluj"_s});
        QCOMPARE(file->translations(u"home-view"_s, u"Cancel"_s), QStringList{u"Przerwij"_s});
        QCOMPARE(file->translations({}, u"Line\n\"two\" \\ \t."_s),
                 QStringList{u"Linia\n\"dwa\" \\ \t."_s});
        QVERIFY(file->translations(u"other"_s, u"Cancel"_s).isEmpty());
        QVERIFY(file->translations({}, u"Gone"_s).isEmpty());
    }

    void readsPlurals() {
        const auto file = parse(header + "msgid \"%d day\"\nmsgid_plural \"%d days\"\n"
                                         "msgstr[0] \"a\"\nmsgstr[1] \"b\"\nmsgstr[2] \"c\"\n");
        QVERIFY(file);
        QCOMPARE(file->pluralRule().form(2), 2);
        QCOMPARE(file->translations({}, u"%d day"_s), QStringList({u"a"_s, u"b"_s, u"c"_s}));
    }

    void missesWhatIsNotTranslated() {
        const auto file = parse(header + "msgid \"One\"\nmsgstr \"\"\n\nmsgid \"Two\"\n"
                                         "msgid_plural \"Twos\"\nmsgstr[0] \"\"\nmsgstr[1] \"\"\n");
        QVERIFY(file);
        QVERIFY(file->translations({}, u"One"_s).isEmpty());
        QVERIFY(file->translations({}, u"Two"_s).isEmpty());
    }

    void acceptsLineEndsOfWindows() {
        QByteArray contents = header + "msgid \"One\"\nmsgstr \"Jeden\"\n";
        const auto file = parse(contents.replace('\n', "\r\n"));
        QVERIFY(file);
        QCOMPARE(file->translations({}, u"One"_s), QStringList{u"Jeden"_s});
    }

    void refusesBrokenFiles_data() {
        QTest::addColumn<QByteArray>("contents");
        QTest::addColumn<QString>("error");
        QTest::newRow("empty") << QByteArray() << u"it has no header"_s;
        QTest::newRow("no end of a text") << header + "msgid \"One\nmsgstr \"\"\n"
                                          << u"line 6 is wrong"_s;
        QTest::newRow("a quote inside") << header + "msgid \"One\" \"Two\"\n"
                                        << u"line 6 is wrong"_s;
        QTest::newRow("a backslash at the end") << header + "msgid \"One\\\"\n"
                                                << u"line 6 is wrong"_s;
        QTest::newRow("an unknown word") << header + "msgfoo \"One\"\n" << u"line 6 is wrong"_s;
        QTest::newRow("a form too early") << header + "msgid \"One\"\nmsgstr[1] \"a\"\n"
                                          << u"line 7 is wrong"_s;
        QTest::newRow("a text of nothing") << QByteArray("\"One\"\n") << u"line 1 is wrong"_s;
        QTest::newRow("not UTF-8") << header + "msgid \"\xff\"\n" << u"it is not UTF-8"_s;
        QTest::newRow("a wrong rule")
            << QByteArray("msgid \"\"\nmsgstr \"Plural-Forms: nplurals=2; plural=x;\\n\"\n")
            << u"it has a wrong rule for plurals"_s;
    }

    void refusesBrokenFiles() {
        QFETCH(QByteArray, contents);
        QFETCH(QString, error);
        QString found;
        QVERIFY(!CatalogFile::parse(contents, &found));
        QCOMPARE(found, error);
    }
};

QTEST_APPLESS_MAIN(CatalogFileTest)
#include "tst_catalog-file.moc"

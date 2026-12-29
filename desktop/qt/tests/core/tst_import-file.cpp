// SPDX-License-Identifier: GPL-3.0-or-later
// "Import contents" of test/unit/private-networks/private-networks.spec.ts.
#include "private-networks/import-file.h"

#include <QFile>
#include <QTemporaryDir>
#include <QTest>

#include <array>

#include <fcntl.h>
#include <sys/stat.h>
#include <unistd.h>

using namespace Qt::StringLiterals;
using namespace krtek::networks;

namespace {

const QByteArray canary = "PrivateKey = canary";

std::optional<SecretBytes> noCode(const QByteArray &) {
    return {};
}

ImportProblem problemOf(const ImportContents &contents) {
    if (contents)
        qFatal("This can be read");
    return contents.error().problem;
}

} // namespace

class ImportFileTest : public QObject {
    Q_OBJECT

private slots:
    void overwritesSecretsWhenNobodyNeedsThemAnyMore() {
        auto secret = std::make_unique<SecretBytes>(canary);
        QCOMPARE(secret->bytes(), canary);
        // A message to the service shares the bytes in the same way.
        const QByteArray shared = secret->bytes();
        auto second = std::make_unique<SecretBytes>(*secret);
        secret.reset();
        QCOMPARE(shared, canary);
        second.reset();
        QCOMPARE(shared, QByteArray(canary.size(), '\0'));

        const ManualTunnel typed{.privateKey = u"canary"_s, .keepalive = u"25"_s};
        auto tunnel = std::make_unique<SecretTunnel>(typed);
        const ManualTunnel sent = tunnel->tunnel();
        QCOMPARE(sent.privateKey, u"canary"_s);
        tunnel.reset();
        QCOMPARE(sent.privateKey, QString(6, QChar(0)));
        QCOMPARE(sent.keepalive, QString(2, QChar(0)));
        QCOMPARE(typed.privateKey, u"canary"_s);
    }

    void refusesTextThatIsTooLargeOrNotText() {
        QCOMPARE(readImportText(QString::fromUtf8(canary)).value().bytes(), canary);
        QVERIFY(readImportText(QString(maxImportBytes, u'x')));
        QCOMPARE(problemOf(readImportText(QString(maxImportBytes + 1, u'x'))),
                 ImportProblem::InputTooLarge);
        QCOMPARE(problemOf(readImportText(QString(maxImportBytes / 2, u'\u8239'))),
                 ImportProblem::InputTooLarge);
        QCOMPARE(problemOf(readImportText(QChar(0xd800))), ImportProblem::InvalidInput);
    }

    void readsFilesUpToTheLimit() {
        QCOMPARE(readImportFile(write(canary), noCode).value().bytes(), canary);
        const auto atLimit = readImportFile(write(QByteArray(maxImportBytes, 'x')), noCode);
        QCOMPARE(atLimit.value().bytes().size(), maxImportBytes);
        QCOMPARE(problemOf(readImportFile(write(QByteArray(maxImportBytes + 1, 'x')), noCode)),
                 ImportProblem::InputTooLarge);
        QCOMPARE(problemOf(readImportFile(write("a\xff"
                                                "b"),
                                          noCode)),
                 ImportProblem::InvalidInput);
    }

    void overwritesWhatItHasReadBeforeAnError() {
        std::array<int, 2> pipe{};
        QCOMPARE(::pipe2(pipe.data(), O_NONBLOCK | O_CLOEXEC), 0);
        const auto [reader, writer] = pipe;
        QCOMPARE(::write(writer, canary.constData(), size_t(canary.size())), canary.size());
        QByteArray buffer(2 * canary.size(), 'x');
        // It is not at its end, and has nothing more for now.
        QVERIFY(!readSecret(reader, buffer));
        QCOMPARE(buffer, QByteArray(2 * canary.size(), '\0'));
        QCOMPARE(::write(writer, canary.constData(), size_t(canary.size())), canary.size());
        ::close(writer);
        QCOMPARE(readSecret(reader, buffer), canary.size());
        QVERIFY(buffer.startsWith(canary));
        ::close(reader);
    }

    // None of them may keep it waiting.
    void onlyReadsRegularFiles() {
        const QString pipe = m_folder.filePath(u"pipe"_s);
        QCOMPARE(::mkfifo(QFile::encodeName(pipe).constData(), 0600), 0);
        const QString link = m_folder.filePath(u"link"_s);
        QVERIFY(QFile::link(write(canary), link));
        QVERIFY(readImportFile(link, noCode));
        for (const QString &path :
             {pipe, m_folder.path(), m_folder.filePath(u"missing"_s), u"/dev/zero"_s, QString()})
            QCOMPARE(problemOf(readImportFile(path, noCode)), ImportProblem::FileUnreadable);
    }

    void readsTheCodeInAPicture() {
        for (const QByteArray &start : {QByteArray("\x89PNG"), QByteArray("\xff\xd8\xff")}) {
            // Larger than a configuration may be.
            const QByteArray picture = start + QByteArray(maxImportBytes, 1);
            const QString path = write(picture);
            const auto contents = readImportFile(path, [&picture](const QByteArray &seen) {
                return seen == picture ? std::optional(SecretBytes(canary)) : std::nullopt;
            });
            QCOMPARE(contents.value().bytes(), canary);
            QCOMPARE(problemOf(readImportFile(path, noCode)), ImportProblem::FileUnreadable);
        }
    }

    void doesNotDecodeAPictureThatIsTooLarge() {
        bool wasDecoded = false;
        const auto decode = [&wasDecoded](const QByteArray &) -> std::optional<SecretBytes> {
            wasDecoded = true;
            return {};
        };
        const QString path = write("\x89PNG" + QByteArray(maxPictureBytes, 1));
        QCOMPARE(problemOf(readImportFile(path, decode)), ImportProblem::FileUnreadable);
        QVERIFY(!wasDecoded);
    }

private:
    QString write(const QByteArray &contents) {
        const QString path = m_folder.filePath(u"tunnel.conf"_s);
        QFile file(path);
        if (!file.open(QIODevice::WriteOnly) || file.write(contents) != contents.size())
            qFatal("The file can't be written");
        return path;
    }

    QTemporaryDir m_folder;
};

QTEST_GUILESS_MAIN(ImportFileTest)
#include "tst_import-file.moc"

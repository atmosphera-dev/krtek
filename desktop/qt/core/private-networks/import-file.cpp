// SPDX-License-Identifier: GPL-3.0-or-later
#include "private-networks/import-file.h"

#include <QFile>
#include <QScopeGuard>

#include <cerrno>

#include <fcntl.h>
#include <sys/stat.h>
#include <unistd.h>

namespace krtek::networks {
namespace {

ImportContents checkContents(QByteArrayView contents) {
    if (contents.size() > maxImportBytes)
        return ImportError{ImportProblem::InputTooLarge};
    if (!QUtf8StringView(contents).isValidUtf8())
        return ImportError{ImportProblem::InvalidInput};
    return SecretBytes(contents);
}

bool isPicture(QByteArrayView contents) {
    return contents.startsWith("\x89PNG") || contents.startsWith("\xff\xd8\xff");
}

// Opening a pipe or a device could wait forever, so it is opened without waiting and then looked at.
int openRegularFile(const QString &path) {
    const int file =
        ::open(QFile::encodeName(path).constData(), O_RDONLY | O_NONBLOCK | O_NOCTTY | O_CLOEXEC);
    struct stat status{};
    if (file >= 0 && (::fstat(file, &status) != 0 || !S_ISREG(status.st_mode))) {
        ::close(file);
        return -1;
    }
    return file;
}

} // namespace

// Doesn't trust the reported size, which some file systems leave at zero.
std::optional<qsizetype> readSecret(int file, QByteArray &buffer) {
    qsizetype length = 0;
    while (length < buffer.size()) {
        const auto count = ::read(file, buffer.data() + length, size_t(buffer.size() - length));
        if (count == 0)
            break;
        if (count > 0) {
            length += count;
        } else if (errno != EINTR) {
            wipe(buffer);
            return {};
        }
    }
    return length;
}

ImportContents readImportText(const QString &text) {
    if (text.size() > maxImportBytes)
        return ImportError{ImportProblem::InputTooLarge};
    if (!text.isValidUtf16())
        return ImportError{ImportProblem::InvalidInput};
    QByteArray bytes = text.toUtf8();
    const auto cleaner = qScopeGuard([&bytes] { wipe(bytes); });
    return checkContents(bytes);
}

ImportContents readImportFile(const QString &path, const ReadQrCode &readQrCode) {
    const ImportError unreadable{ImportProblem::FileUnreadable};
    const int file = openRegularFile(path);
    if (file < 0)
        return unreadable;
    // One buffer of the largest size, because one that grows leaves copies behind.
    QByteArray buffer(maxPictureBytes + 1, Qt::Uninitialized);
    const auto length = readSecret(file, buffer);
    ::close(file);
    buffer.truncate(length.value_or(0));
    const auto cleaner = qScopeGuard([&buffer] { wipe(buffer); });
    if (!length)
        return unreadable;
    if (!isPicture(buffer))
        return checkContents(buffer);
    if (buffer.size() > maxPictureBytes)
        return ImportError{ImportProblem::PictureTooLarge};
    const auto code = readQrCode(buffer);
    return code ? checkContents(code->bytes())
                : ImportContents(ImportError{ImportProblem::NoQrCode});
}

} // namespace krtek::networks

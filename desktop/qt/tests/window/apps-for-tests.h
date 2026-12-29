// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QDir>
#include <QFile>
#include <QTemporaryDir>
#include <QTest>

// A computer with made-up apps, and a stand-in for krtek-exclude and the other programs that the app
// starts. Has to exist before the app.
class AppsForTests {
public:
    AppsForTests() {
        if (!m_folder.isValid())
            qFatal("There is no place for the apps of a test");
        qputenv("HOME", QFile::encodeName(path(QStringLiteral("home"))));
        qputenv("XDG_DATA_DIRS", QFile::encodeName(path(QStringLiteral("share"))));
        qputenv("APPS_FOR_TESTS", QFile::encodeName(m_folder.path()));
        qputenv("PATH", QFile::encodeName(path(QStringLiteral("bin"))) + ':' + m_path);
        // An app with "missing" in its name can't be started.
        addProgram(QStringLiteral("krtek-exclude"),
                   "printf '%s|' \"$@\" >>\"$APPS_FOR_TESTS/started\"\n"
                   "case \"$1\" in *missing*) exit 1;; esac\n");
    }
    ~AppsForTests() {
        qputenv("PATH", m_path);
        qputenv("HOME", m_home);
    }
    Q_DISABLE_COPY_MOVE(AppsForTests)

    QString path(const QString &name) const { return m_folder.filePath(name); }

    void add(const QString &name, const QByteArray &contents) const {
        QDir().mkpath(QFileInfo(path(name)).path());
        QFile file(path(name));
        if (!file.open(QFile::WriteOnly) || file.write(contents) != contents.size())
            qFatal("%ls can't be written", qUtf16Printable(name));
    }

    // `color`: of the square that is its icon. Without one it has none.
    void addApp(const QByteArray &name, const QByteArray &exec,
                const QByteArray &color = {}) const {
        const QString file = QString::fromLatin1(name).toLower().replace(u' ', u'-');
        add(QStringLiteral("share/applications/%1.desktop").arg(file),
            "[Desktop Entry]\nType=Application\nName=" + name + "\nExec=" + exec +
                "\nIcon=" + file.toLatin1() + '\n');
        if (!color.isEmpty())
            add(QStringLiteral("share/icons/hicolor/scalable/apps/%1.svg").arg(file),
                "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"32\" height=\"32\"><rect "
                "x=\"2\" "
                "y=\"2\" width=\"28\" height=\"28\" rx=\"6\" fill=\"" +
                    color + "\"/></svg>\n");
    }

    void addProgram(const QString &name, const QByteArray &lines) const {
        const QString file = QStringLiteral("bin/") + name;
        add(file, "#!/bin/sh\n" + lines);
        QFile::setPermissions(path(file), QFile::ReadOwner | QFile::WriteOwner | QFile::ExeOwner);
    }

    QByteArray read(const QString &name) const {
        QFile file(path(name));
        return file.open(QFile::ReadOnly) ? file.readAll() : QByteArray();
    }
    // Waits until it was started once.
    QByteArray waitForStarted() const {
        if (!QTest::qWaitFor([this] { return !read(QStringLiteral("started")).isEmpty(); }, 20'000))
            qFatal("Nothing was started");
        return takeStarted();
    }
    // What krtek-exclude was given since the last question, each argument with "|" behind it.
    QByteArray takeStarted() const {
        const auto started = read(QStringLiteral("started"));
        QFile::remove(path(QStringLiteral("started")));
        return started;
    }

private:
    const QByteArray m_path = qgetenv("PATH");
    const QByteArray m_home = qgetenv("HOME");
    const QTemporaryDir m_folder;
};

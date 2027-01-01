// SPDX-License-Identifier: GPL-3.0-or-later
// Shows the controls in all their states, one page after the other, and saves pictures of them.
#include "catalog.h"
#include "fonts.h"
#include "tr.h"

#include <QCommandLineParser>
#include <QDir>
#include <QGuiApplication>
#include <QQmlApplicationEngine>
#include <QQuickItem>
#include <QQuickWindow>
#include <QTimer>

#include <optional>

using namespace Qt::StringLiterals;

namespace {

QStringList pages() {
    QStringList names;
    for (const auto &file : QDir(QStringLiteral(KRTEK_GALLERY)).entryList({u"*Page.qml"_s}))
        names << file.chopped(8);
    return names;
}

QSize sizeFrom(const QString &text) {
    return {text.section(u'x', 0, 0).toInt(), text.section(u'x', 1, 1).toInt()};
}

// Shows a page until the window is closed, or until its picture is saved.
int show(const QCommandLineParser &options, const krtek::Catalog &catalog) {
    QQmlApplicationEngine engine;
    engine.singletonInstance<krtek::ui::Tr *>("Krtek.Ui", "Tr")->setCatalog(&catalog);
    engine.singletonInstance<QObject *>("Krtek.Ui", "Theme")
        ->setProperty("reducedMotion", options.isSet(u"reduced-motion"_s));
    const QSize size = sizeFrom(options.value(u"size"_s));
    engine.setInitialProperties({{u"page"_s, options.value(u"page"_s) + "Page.qml"_L1},
                                 {u"width"_s, size.width()},
                                 {u"height"_s, size.height()}});
    engine.load(QUrl::fromLocalFile(QStringLiteral(KRTEK_GALLERY "/Gallery.qml")));
    auto *window = qobject_cast<QQuickWindow *>(engine.rootObjects().value(0));
    if (!window)
        return 1;
    if (options.isSet(u"save"_s)) {
        QTimer::singleShot(options.value(u"after"_s).toInt(), window, [&] {
            QCoreApplication::exit(window->grabWindow().save(options.value(u"save"_s)) ? 0 : 1);
        });
    }
    return QGuiApplication::exec();
}

} // namespace

int main(int argc, char **argv) {
    const QGuiApplication application(argc, argv);
    QCommandLineParser options;
    options.addHelpOption();
    options.addOptions({
        {u"list"_s, u"Print the names of the pages"_s},
        {u"page"_s, u"Show this page"_s, u"name"_s, pages().value(0)},
        {u"size"_s, u"Size of the window"_s, u"width>x<height"_s, u"800x640"_s},
        {u"language"_s, u"Language of the texts"_s, u"code"_s, u"en"_s},
        {u"reduced-motion"_s, u"As if the desktop asked for it"_s},
        {u"save"_s, u"Save a picture and quit"_s, u"file"_s},
        {u"after"_s, u"Milliseconds before the picture"_s, u"time"_s, u"700"_s},
    });
    options.process(application);
    if (options.isSet(u"list"_s)) {
        QTextStream(stdout) << pages().join(u'\n') << Qt::endl;
        return 0;
    }

    krtek::ui::installFonts();
    krtek::Catalog catalog;
    catalog.setLanguage(options.value(u"language"_s));
    const int status = show(options, catalog);
    // A dialog that is still open gives what dims the window to deleteLater() when it goes, and by then no
    // event loop runs any more that would do it.
    QCoreApplication::sendPostedEvents(nullptr, QEvent::DeferredDelete);
    return status;
}

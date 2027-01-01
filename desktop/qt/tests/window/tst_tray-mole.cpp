// SPDX-License-Identifier: GPL-3.0-or-later
// The mole in the tray, the one in the window and the one on the icon of the window are always the same.
#include "app-for-tests.h"
#include "mascot-item.h"
#include "tray.h"

#include <QImage>
#include <QMetaEnum>

using namespace Qt::StringLiterals;
using namespace krtek;
using app::TrayImages;
using mascot::Picture;

namespace {

TrayImages imagesOf(Picture picture) {
    TrayImages images;
    for (const int size : {16, 32, 48, 64}) {
        const auto file = u":/krtek/tray/%1-%2.png"_s.arg(mascot::fileName(picture)).arg(size);
        const QImage image(file);
        if (image.size() != QSize(size, size) || !image.hasAlphaChannel() ||
            image.pixelColor(0, 0).alpha() != 0)
            qFatal("%ls is not a picture for the tray", qUtf16Printable(file));
        images << app::toTrayImage(image);
    }
    return images;
}

QIcon iconOf(Picture picture) {
    return app::TrayPictures().icon(picture);
}

TrayImages imagesOf(const QIcon &icon) {
    TrayImages images;
    for (const int size : {16, 32, 48, 64})
        images << app::toTrayImage(icon.pixmap(QSize(size, size), 1).toImage());
    return images;
}

} // namespace

class TrayMoleTest : public QObject {
    Q_OBJECT

private slots:
    void agreesWithTheWindowInEveryScene() {
        AppForTests app(u"logged-in"_s);
        app::Tray tray(app.catalog, app.preferences, app.session.service, app.session.account,
                       app.session.home, app.session.connection, QDBusConnection::sessionBus());
        tray.setReducedMotion(true);
        auto *mole = qobject_cast<ui::Mascot *>(app.item(u"mascot"_s));
        QVERIFY(mole);
        QTRY_VERIFY(tray.item().images() == imagesOf(Picture::Disconnected));

        QSet<Picture> seen;
        const auto scenes = app.service.control(u"scenes"_s).toObject().keys();
        QVERIFY(scenes.size() > 50);
        for (const QString &scene : scenes) {
            app.showScene(scene);
            const Picture inWindow = mole->destination();
            QVERIFY2(tray.item().images() == imagesOf(inWindow), qPrintable(scene));
            if (mole->established() == inWindow)
                QVERIFY2(imagesOf(app.window.icon()) == imagesOf(iconOf(inWindow)),
                         qPrintable(scene));
            const QString headline =
                app.session.home.state().known
                    ? home::hero(app.session.home.state(), {}, app.catalog).headline
                    : QString();
            QVERIFY2(tray.item().tooltip().title.startsWith(headline), qPrintable(scene));
            if (mole->established() == inWindow)
                seen << inWindow;
        }
        // Every state of the two connections has its picture, and a scene.
        const auto all = QMetaEnum::fromType<Picture>();
        for (int i = 0; i < all.keyCount(); ++i)
            QVERIFY2(seen.contains(static_cast<Picture>(all.value(i))), all.key(i));
    }

    // Each picture has its four sizes, as they were drawn.
    void hasAnIconForEachState() {
        const auto all = QMetaEnum::fromType<Picture>();
        QCOMPARE(all.keyCount(), 9);
        QList<TrayImages> seen;
        for (int i = 0; i < all.keyCount(); ++i) {
            const auto picture = static_cast<Picture>(all.value(i));
            const auto icon = iconOf(picture);
            QCOMPARE(icon.availableSizes(), (QList<QSize>{{16, 16}, {32, 32}, {48, 48}, {64, 64}}));
            for (const int size : {16, 32, 48, 64}) {
                constexpr auto format = QImage::Format_ARGB32_Premultiplied;
                const QImage drawn(
                    u":/krtek/tray/%1-%2.png"_s.arg(mascot::fileName(picture)).arg(size));
                QCOMPARE(icon.pixmap(QSize(size, size), 1).toImage().convertToFormat(format),
                         drawn.convertToFormat(format));
            }
            QVERIFY(!seen.contains(imagesOf(icon)));
            seen << imagesOf(icon);
        }
    }

    void changesTheIconOfTheWindowOnlyWhenAStateIsReached() {
        AppForTests app(u"connecting"_s);
        const auto shows = [&app](Picture picture) {
            return imagesOf(app.window.icon()) == imagesOf(iconOf(picture));
        };
        QVERIFY(shows(Picture::Disconnected));
        app.showScene(u"connected"_s);
        QVERIFY(shows(Picture::Mullvad));
        app.showScene(u"connecting"_s);
        QVERIFY(shows(Picture::Mullvad));
        app.showScene(u"disconnecting"_s);
        QVERIFY(shows(Picture::Disconnected));
        app.showScene(u"connected"_s);
        QVERIFY(shows(Picture::Mullvad));
        // Nobody knows any more.
        app.service.kill();
        QTRY_COMPARE(app.route(), Route::Launch);
        QVERIFY(shows(Picture::Disconnected));
    }
};

QTEST_MAIN(TrayMoleTest)
#include "tst_tray-mole.moc"

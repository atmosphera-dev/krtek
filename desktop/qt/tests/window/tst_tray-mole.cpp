// SPDX-License-Identifier: GPL-3.0-or-later
// The mole in the tray and the one in the window are always the same.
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
            const QString headline =
                app.session.home.state().known
                    ? home::hero(app.session.home.state(), {}, app.catalog).headline
                    : QString();
            QVERIFY2(tray.item().tooltip().title.startsWith(headline), qPrintable(scene));
            seen << inWindow;
        }
        // Every state of the two connections has its picture, and a scene.
        const auto all = QMetaEnum::fromType<Picture>();
        for (int i = 0; i < all.keyCount(); ++i)
            QVERIFY2(seen.contains(static_cast<Picture>(all.value(i))), all.key(i));
    }
};

QTEST_MAIN(TrayMoleTest)
#include "tst_tray-mole.moc"

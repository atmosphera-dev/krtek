// SPDX-License-Identifier: GPL-3.0-or-later
#include "fonts.h"

#include <QDirIterator>
#include <QFont>
#include <QFontDatabase>
#include <QQuickWindow>

using namespace Qt::StringLiterals;

namespace krtek::ui {

void installFonts() {
    QDirIterator files(u":/krtek/fonts"_s);
    while (files.hasNext()) {
        const QString file = files.next();
        if (QFontDatabase::addApplicationFont(file) < 0)
            qWarning("%s can't be used", qPrintable(file));
    }
    const QStringList gaps{u"Open Sans"_s, u"Noto Sans Myanmar"_s, u"Noto Sans Thai"_s};
    const QString body = u"Atkinson Hyperlegible Next"_s;
    QFont::insertSubstitutions(body, gaps);
    QFont::insertSubstitutions(u"Fraunces"_s, QStringList{body} + gaps);
    // As sharp as the text of other programs.
    QQuickWindow::setTextRenderType(QQuickWindow::NativeTextRendering);
}

} // namespace krtek::ui

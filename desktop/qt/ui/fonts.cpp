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

void useLettersOf(const QString &language) {
    // The end of the names of the two families that systems have.
    static const QHash<QString, QString> ends{
        {u"ja"_s, u"JP"_s}, {u"ko"_s, u"KR"_s}, {u"zh-CN"_s, u"SC"_s}, {u"zh-TW"_s, u"TC"_s}};
    QStringList families;
    if (const auto end = ends.value(language); !end.isEmpty())
        families = {u"Noto Sans CJK "_s + end, u"Noto Sans "_s + end, u"Source Han Sans "_s + end};
    QFontDatabase::setApplicationFallbackFontFamilies(QChar::Script_Han, families);
}

} // namespace krtek::ui

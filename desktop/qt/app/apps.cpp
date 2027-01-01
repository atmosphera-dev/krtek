// SPDX-License-Identifier: GPL-3.0-or-later
#include "apps.h"

#include <QImageReader>
#include <QPromise>
#include <QThreadPool>

#include <memory>

namespace krtek::app {
namespace {

// A row has no picture rather than one that can't be drawn.
void forgetBrokenPictures(QList<desktop::App> &apps) {
    for (auto &app : apps) {
        if (!app.iconPath.isEmpty() && !QImageReader(app.iconPath).canRead())
            app.iconPath.clear();
    }
}

} // namespace

Apps::Apps(const Options &options)
    : m_options(options), m_starter(options.excludeProgram, options.startTime) {}

QFuture<QList<desktop::App>> Apps::read(const QString &language) const {
    const auto promise = std::make_shared<QPromise<QList<desktop::App>>>();
    promise->start();
    QThreadPool::globalInstance()->start([promise, language, read = m_options.read] {
        auto apps = read(language);
        forgetBrokenPictures(apps);
        promise->addResult(apps);
        promise->finish();
    });
    return promise->future();
}

} // namespace krtek::app

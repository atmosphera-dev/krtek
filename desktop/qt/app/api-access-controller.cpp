// SPDX-License-Identifier: GPL-3.0-or-later
#include "api-access-controller.h"

using namespace Qt::StringLiterals;

namespace krtek::app {

ApiAccessController::ApiAccessController(Session &session) : m_session(session) {
    using Service = service::ServiceState;
    connect(&session.service, &Service::settingsChanged, this, &ApiAccessController::update);
    connect(&session.service, &Service::currentAccessMethodChanged, this,
            &ApiAccessController::update);
    connect(&session.catalog, &Catalog::languageChanged, this, &ApiAccessController::update);
    update();
}

void ApiAccessController::setOn(const QString &id, bool on) {
    m_session.mullvadSettings.setAccessMethodOn(id, on);
}

ApiTest &ApiAccessController::testOf(const QString &id) {
    auto *&test = m_tests[id];
    if (!test) {
        test = new ApiTest({.shown = m_session.options.apiResultTime}, this);
        connect(test, &ApiTest::changed, this, &ApiAccessController::update);
    }
    return *test;
}

void ApiAccessController::use(const QString &id) {
    testOf(id).waitFor(m_session.mullvadSettings.useAccessMethod(id));
}

void ApiAccessController::test(const QString &id) {
    testOf(id).waitFor(m_session.mullvadSettings.testAccessMethod(id));
}

void ApiAccessController::add() {
    m_session.navigation.push(Route::EditApiAccessMethods);
}

void ApiAccessController::edit(const QString &id) {
    m_session.navigation.push(Route::EditApiAccessMethods, {{u"id"_s, id}});
}

void ApiAccessController::askToDelete(const QString &id) {
    const auto method = settings::findAccessMethod(m_session.service.settings().accessMethods, id);
    if (!method)
        return;
    m_askedId = id;
    m_question = m_session.catalog.text(translatable("api-access-methods-view", "Delete %(name)s?"),
                                        TextArguments(QVariantMap{{u"name"_s, method->name}}));
    m_asks = true;
    lookWhetherItIsInUse();
}

// It can come into use while the user reads the question.
void ApiAccessController::lookWhetherItIsInUse() {
    if (!m_asks)
        return;
    m_deletesInUse = m_askedId == m_session.service.currentAccessMethod().id;
    emit changed();
}

void ApiAccessController::keep() {
    m_asks = false;
    emit changed();
}

void ApiAccessController::confirmDeletion() {
    m_session.mullvadSettings.removeAccessMethod(m_askedId);
    keep();
}

void ApiAccessController::update() {
    QHash<QString, settings::AccessTest> tests;
    for (auto it = m_tests.cbegin(); it != m_tests.cend(); ++it)
        tests.insert(it.key(), it.value()->state());
    m_methods.setRows(settings::accessMethodRows(m_session.service.settings().accessMethods,
                                                 m_session.service.currentAccessMethod().id, tests,
                                                 m_session.catalog));
    lookWhetherItIsInUse();
}

} // namespace krtek::app

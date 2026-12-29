// SPDX-License-Identifier: GPL-3.0-or-later
#include "access-method-controller.h"

using namespace Qt::StringLiterals;

namespace krtek::app {

using proxies::ProxyField;

namespace {

QVariantMap option(const QVariant &value, const QString &text) {
    return {{u"value"_s, value}, {u"text"_s, text}};
}

} // namespace

AccessMethodController::AccessMethodController(Session &session, const PageEntry &entry)
    : EditorController(session), m_id(entry.arguments.value(u"id"_s).toString()),
      m_form(settings::findAccessMethod(session.service.settings().accessMethods, m_id),
             session.service.shadowsocksCiphers()),
      m_test({.least = session.options.leastApiTestTime}) {
    using Service = service::ServiceState;
    m_saveSoon.setSingleShot(true);
    m_saveSoon.setInterval(session.options.apiReachableTime);
    connect(&m_saveSoon, &QTimer::timeout, this, &AccessMethodController::store);
    connect(&m_test, &ApiTest::changed, this, &AccessMethodController::onTestChanged);
    connect(&session.service, &Service::settingsChanged, this,
            &AccessMethodController::onSettingsChanged);
    connect(&session.service, &Service::shadowsocksCiphersChanged, this, [this] {
        m_form.setCiphers(m_session.service.shadowsocksCiphers());
        update();
    });
    connect(&session.catalog, &Catalog::languageChanged, this, &AccessMethodController::update);
    onSettingsChanged();
}

bool AccessMethodController::isGone() const {
    return !isNew() &&
           !settings::findAccessMethod(m_session.service.settings().accessMethods, m_id);
}

QVariantList AccessMethodController::types() const {
    const auto names = proxies::proxyTypeNames(m_session.catalog);
    QVariantList options;
    for (int type = 0; type < names.size(); ++type)
        options << option(type, names[type]);
    return options;
}

QVariantList AccessMethodController::ciphers() const {
    QVariantList options;
    for (const auto &cipher : m_form.ciphers())
        options << option(cipher, cipher);
    return options;
}

QVariantList AccessMethodController::protocols() const {
    return {option(false, u"TCP"_s), option(true, u"UDP"_s)};
}

QString AccessMethodController::problemOf(ProxyField field) const {
    return m_form.isWrong(field) ? proxies::problemText(field, m_session.catalog) : QString();
}

AccessMethodController::TestStage AccessMethodController::testStage() const {
    const auto &test = m_test.state();
    if (test.isRunning)
        return TestStage::Running;
    if (!test.isReachable)
        return TestStage::None;
    return *test.isReachable ? TestStage::Reachable : TestStage::Unreachable;
}

void AccessMethodController::edit(const std::function<void()> &change) {
    change();
    m_refusal.reset();
    update();
}

void AccessMethodController::type(ProxyField field, const QString &text) {
    edit([&] { m_form.type(field, text); });
}

void AccessMethodController::setType(proxies::ProxyType type) {
    edit([&] { m_form.setType(type); });
}

void AccessMethodController::setCipher(const QString &cipher) {
    edit([&] { m_form.setCipher(cipher); });
}

void AccessMethodController::setHasLogin(bool hasLogin) {
    edit([&] { m_form.setHasLogin(hasLogin); });
}

void AccessMethodController::setUsesUdp(bool usesUdp) {
    edit([&] { m_form.setUsesUdp(usesUdp); });
}

void AccessMethodController::save() {
    if (!canSave() || testStage() != TestStage::None)
        return;
    m_test.waitFor(
        m_session.mullvadSettings.testProxy(std::get<settings::Proxy>(m_form.method().method)));
}

void AccessMethodController::onTestChanged() {
    if (testStage() == TestStage::Reachable)
        m_saveSoon.start();
    update();
}

void AccessMethodController::cancelTest() {
    // It is about to be saved.
    if (testStage() != TestStage::Reachable)
        m_test.forget();
}

void AccessMethodController::saveAnyway() {
    if (testStage() == TestStage::Unreachable)
        store();
}

void AccessMethodController::store() {
    m_isStoring = true;
    m_refusal.reset();
    m_test.forget();
    update();
    m_session.mullvadSettings.saveAccessMethod(m_form.method())
        .then(this, [this](const std::optional<settings::NameError> &refusal) {
            m_isStoring = false;
            m_refusal = refusal;
            if (refusal)
                update();
            else
                closeSaved();
        });
}

void AccessMethodController::onSettingsChanged() {
    QStringList names;
    for (const auto &method : m_session.service.settings().accessMethods.custom) {
        if (method.id != m_id)
            names << method.name;
    }
    m_form.setUsedNames(names);
    update();
}

void AccessMethodController::update() {
    const auto problem = m_form.shownProblem();
    const auto &catalog = m_session.catalog;
    setFooter({.isDirty = !isGone() && m_form.hasChanges(),
               .isSaving = m_isStoring,
               .canSave = !isGone() && !m_isStoring && m_form.isComplete(),
               .errorText = m_refusal ? proxies::problemText(*m_refusal, catalog)
                            : problem ? proxies::problemText(*problem, catalog)
                                      : QString()});
    emit changed();
}

} // namespace krtek::app

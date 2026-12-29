// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "api-test.h"
#include "editor-controller.h"
#include "settings/access-method-form.h"

namespace krtek::app {

// "Add method" and "Edit method" of "API access". It tests the method before it saves it.
class AccessMethodController : public EditorController {
    Q_OBJECT
    QML_ELEMENT
    QML_UNCREATABLE("C++ makes it")
    Q_PROPERTY(bool isNew READ isNew CONSTANT)
    // Somebody else has deleted it.
    Q_PROPERTY(bool isGone READ isGone NOTIFY changed)
    Q_PROPERTY(krtek::proxies::ProxyFields fields READ fields NOTIFY changed)
    // What can be chosen, each {value, text}.
    Q_PROPERTY(QVariantList types READ types NOTIFY changed)
    Q_PROPERTY(QVariantList ciphers READ ciphers NOTIFY changed)
    Q_PROPERTY(QVariantList protocols READ protocols CONSTANT)
    // What is wrong with each field, or nothing.
    Q_PROPERTY(QString nameProblem READ nameProblem NOTIFY changed)
    Q_PROPERTY(QString addressProblem READ addressProblem NOTIFY changed)
    Q_PROPERTY(QString portProblem READ portProblem NOTIFY changed)
    Q_PROPERTY(QString localPortProblem READ localPortProblem NOTIFY changed)
    // Everything that the line above the buttons can say.
    Q_PROPERTY(QStringList problems READ problems NOTIFY changed)
    Q_PROPERTY(TestStage testStage READ testStage NOTIFY changed)

public:
    enum class TestStage { None, Running, Reachable, Unreachable };
    Q_ENUM(TestStage)

    AccessMethodController(Session &session, const PageEntry &entry);

    bool isNew() const { return m_id.isEmpty(); }
    bool isGone() const;
    const proxies::ProxyFields &fields() const { return m_form.fields(); }
    QVariantList types() const;
    QVariantList ciphers() const;
    // The value is whether it is UDP.
    QVariantList protocols() const;
    QString nameProblem() const { return problemOf(proxies::ProxyField::Name); }
    QString addressProblem() const { return problemOf(proxies::ProxyField::Address); }
    QString portProblem() const { return problemOf(proxies::ProxyField::Port); }
    QString localPortProblem() const { return problemOf(proxies::ProxyField::LocalPort); }
    QStringList problems() const { return proxies::problemTexts(m_session.catalog); }
    TestStage testStage() const;

    Q_INVOKABLE void type(krtek::proxies::ProxyField field, const QString &text);
    Q_INVOKABLE void setType(krtek::proxies::ProxyType type);
    Q_INVOKABLE void setCipher(const QString &cipher);
    Q_INVOKABLE void setHasLogin(bool hasLogin);
    Q_INVOKABLE void setUsesUdp(bool usesUdp);

    // Tests it, and saves it if that works.
    void save() override;
    // It could not be reached, or the user doesn't want to wait.
    Q_INVOKABLE void saveAnyway();
    Q_INVOKABLE void cancelTest();

signals:
    void changed();

private:
    QString problemOf(proxies::ProxyField field) const;
    void edit(const std::function<void()> &change);
    void onTestChanged();
    void store();
    void onSettingsChanged();
    void update();

    const QString m_id;
    proxies::AccessMethodForm m_form;
    ApiTest m_test;
    QTimer m_saveSoon;
    bool m_isStoring = false;
    // The service did not take it.
    std::optional<settings::NameError> m_refusal;
};

} // namespace krtek::app

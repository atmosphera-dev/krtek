// SPDX-License-Identifier: GPL-3.0-or-later
// "Adding a WireGuard tunnel" of test/unit/wireguard/wireguard-screens.spec.ts.
#include "private-networks/manual-tunnel.h"

#include <QSet>
#include <QTest>

using namespace Qt::StringLiterals;
using namespace krtek;
using namespace krtek::networks;

namespace {

QVariantMap filledForm() {
    QVariantMap form;
    for (const ManualField &field : manualFields())
        form[field.name] = field.isRequired ? u"my "_s + field.name : QString();
    return form;
}

} // namespace

class ManualTunnelTest : public QObject {
    Q_OBJECT

private slots:
    void hasALabelForAllNineFields() {
        const Catalog catalog;
        QSet<QString> labels;
        for (const ManualField &field : manualFields())
            labels << manualFieldLabel(field.name, catalog);
        QCOMPARE(manualFields().size(), 9);
        QCOMPARE(labels.size(), 9);
    }

    void masksExactlyTheKeysThatAreSecret() {
        QStringList secrets;
        for (const ManualField &field : manualFields()) {
            if (field.isSecret)
                secrets << field.name;
        }
        QCOMPARE(secrets, (QStringList{u"privateKey"_s, u"presharedKey"_s}));
    }

    void readsTheFormAsItIs() {
        QVariantMap form;
        for (const ManualField &field : manualFields())
            form[field.name] = u" my "_s + field.name;
        const ManualTunnel typed = readManualTunnel(form);
        for (const ManualField &field : manualFields())
            QCOMPARE(typed.*field.text, u" my "_s + field.name);
        QCOMPARE(readManualTunnel({}).privateKey, QString());
    }

    void isCompleteWithEveryRequiredField() {
        QCOMPARE(manualProgress({}), ManualProgress());
        QCOMPARE(manualProgress(readManualTunnel(filledForm())), (ManualProgress{true, true}));
        for (const ManualField &field : manualFields()) {
            QVariantMap form = filledForm();
            form[field.name] = u"  "_s;
            QCOMPARE(manualProgress(readManualTunnel(form)).isComplete, !field.isRequired);
        }
        QCOMPARE(manualProgress({.mtu = u"1"_s}), (ManualProgress{true, false}));
    }
};

QTEST_APPLESS_MAIN(ManualTunnelTest)
#include "tst_manual-tunnel.moc"

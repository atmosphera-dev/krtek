// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "catalog.h"
#include "private-networks/split-dns-page.h"

#include <qqmlregistration.h>

namespace krtek::app {

// The fields of split DNS, in their own editor and in the review of an import. It shows a draft and asks
// for another one with `edited()`.
class SplitDnsForm : public QObject {
    Q_OBJECT
    QML_ELEMENT
    QML_UNCREATABLE("C++ makes it")
    Q_PROPERTY(krtek::networks::SplitDnsFields state READ state NOTIFY changed)
    Q_PROPERTY(krtek::FieldRows *domains READ domains CONSTANT)

public:
    explicit SplitDnsForm(const Catalog &catalog, QObject *parent = nullptr);

    const networks::SplitDnsFields &state() const { return m_state; }
    FieldRows *domains() { return &m_domains; }

    // `explicitPath`: the service knows the paths, see SplitDnsDraft.
    void show(const networks::SplitDnsDraft &draft, const networks::SplitDnsChoices &choices,
              bool explicitPath);

    Q_INVOKABLE void setResolver(const QString &text);
    Q_INVOKABLE void choosePath(krtek::networks::SplitDnsPath path);
    Q_INVOKABLE void chooseRule(const QString &id);

signals:
    void changed();
    void edited(const krtek::networks::SplitDnsDraft &draft);

private:
    const Catalog &m_catalog;
    networks::SplitDnsDraft m_draft;
    networks::SplitDnsChoices m_choices;
    bool m_explicitPath = false;
    networks::SplitDnsFields m_state;
    FieldRows m_domains;
};

} // namespace krtek::app

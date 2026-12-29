// SPDX-License-Identifier: GPL-3.0-or-later
#include "split-dns-form.h"

#include "private-networks/policy-rules.h"

namespace krtek::app {

SplitDnsForm::SplitDnsForm(const Catalog &catalog, QObject *parent)
    : QObject(parent), m_catalog(catalog) {
    connect(&m_domains, &FieldRows::edited, this, [this] {
        auto draft = m_draft;
        draft.domains = m_domains.texts();
        emit edited(draft);
    });
}

void SplitDnsForm::show(const networks::SplitDnsDraft &draft,
                        const networks::SplitDnsChoices &choices, bool explicitPath) {
    // The fields stay the same while the user types in them.
    if (m_domains.texts() != networks::filledTexts(draft.domains))
        m_domains.setTexts(draft.domains);
    m_draft = draft;
    m_choices = choices;
    m_explicitPath = explicitPath;
    m_state = networks::splitDnsFields(draft, choices, m_catalog);
    m_domains.setDescribe(
        [this](const QString &text) { return networks::describeDomain(m_draft, text, m_catalog); });
    emit changed();
}

void SplitDnsForm::setResolver(const QString &text) {
    if (text != m_draft.resolver)
        emit edited(networks::withResolver(m_draft, text));
}

void SplitDnsForm::choosePath(networks::SplitDnsPath path) {
    emit edited(networks::withPath(m_draft, path, m_choices.tunnel, m_explicitPath));
}

void SplitDnsForm::chooseRule(const QString &id) {
    emit edited(networks::withLocalRule(m_draft, id));
}

} // namespace krtek::app

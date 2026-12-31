// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "catalog.h"

#include <QObject>
#include <QPointer>
#include <QVariant>
#include <qqmlregistration.h>

namespace krtek::ui {

// The texts of the language that is used now, see `Tr`.
class Texts : public QObject {
    Q_OBJECT
    QML_ANONYMOUS

public:
    using QObject::QObject;
    void setCatalog(const Catalog *catalog) { m_catalog = catalog; }

    // The arguments are an object for %(name)s, or a list for %s and %d.
    Q_INVOKABLE QString text(const QString &context, const QString &id,
                             const QVariant &arguments = {}) const;
    Q_INVOKABLE QString plural(const QString &context, const QString &one, const QString &many,
                               int number, const QVariant &arguments = {}) const;
    // For `Text.StyledText`.
    Q_INVOKABLE QString styled(const QString &context, const QString &id,
                               const QVariant &arguments = {}) const;
    // A text from `styled` whose bold parts stand out from the others by their color too.
    Q_INVOKABLE QString emphasized(const QString &styled) const;
    // Keep whole catalog entries for translation, then separate a lead sentence for display.
    Q_INVOKABLE QStringList separateLead(QStringList paragraphs, int paragraph) const;
    // Where a text of `texts` is after that. The separated one is what follows its lead, or all of it in a
    // language that has it in one sentence.
    Q_INVOKABLE int lineOf(const QStringList &texts, int separated, int text) const;
    Q_INVOKABLE QStringList separateLastSentence(const QString &text) const;
    Q_INVOKABLE QString boldLead(const QString &plain) const;
    // Of the first sentence, for a text that can be selected and stays plain.
    Q_INVOKABLE int leadLength(const QString &plain) const;
    Q_INVOKABLE QString emphasizeAfterLead(const QString &plain) const;

private:
    QString translation(const QString &context, const QString &id) const;

    QPointer<const Catalog> m_catalog;
};

// The texts for QML: `Tr.now.text("home-view", "Connected")`. `now` changes with the language, and with
// it every text that was made this way. Without a catalog the texts are English.
class Tr : public QObject {
    Q_OBJECT
    QML_ELEMENT
    QML_SINGLETON
    Q_PROPERTY(krtek::ui::Texts *now READ now NOTIFY nowChanged FINAL)

public:
    explicit Tr(QObject *parent = nullptr);

    void setCatalog(const Catalog *catalog);
    Texts *now() const { return m_texts; }

signals:
    void nowChanged();

private:
    QPointer<const Catalog> m_catalog;
    Texts *m_texts;
};

} // namespace krtek::ui

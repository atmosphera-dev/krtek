// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "settings/dns-options.h"

#include <QObject>

namespace krtek::settings {

struct AddressRow {
    Q_GADGET
    Q_PROPERTY(QString key MEMBER key)
    Q_PROPERTY(QString address MEMBER address)
    Q_PROPERTY(bool isEdited MEMBER isEdited)
    Q_PROPERTY(bool isInvalid MEMBER isInvalid)

public:
    // Its place in the list. So a row keeps the focus when its address changes, and the next one gets it
    // when it is removed.
    QString key{};
    QString address{};
    bool isEdited = false;
    bool isInvalid = false; // what is typed in its field

    bool operator==(const AddressRow &) const = default;
};

// The servers of "Use custom DNS server" while the user changes them. One field at a time is open: for a new
// address, or in the place of one that is there. The owner saves what `changeRequested` gives it, tells how
// that went, and passes on new settings.
class DnsEditing : public QObject {
    Q_OBJECT

public:
    using QObject::QObject;

    void setOptions(const DnsOptions &options);
    QList<AddressRow> rows() const;

    // Also while the first address is typed: there is nothing to turn on yet.
    bool isOn() const { return m_options.state == DnsState::Custom || isAdding(); }
    // Not together with Mullvad's own DNS servers that block something.
    bool isAvailable() const;
    bool isOpen() const { return isAvailable() && (isOn() || m_isAwaited); }

    bool isAdding() const { return m_field == newAddress; }
    bool isInvalid() const { return m_isInvalid; }
    // Whether the address, which is a private one, is really meant.
    bool asks() const { return !m_question.isEmpty(); }

    void setOn(bool on);
    void add();
    void edit(qsizetype row);
    void remove(qsizetype row);
    // About the open field.
    void onTyped();
    void submit(const QString &text);
    // The user has gone elsewhere. While they are asked something, the field stays.
    void leave();
    void confirm();
    void refuse();

    // About the save with this number. An older one has nothing to do with the open field any more.
    void onSaved(int save, bool worked);

signals:
    void changed();
    void changeRequested(const krtek::settings::DnsChange &change);
    // The same, for what is in the open field. onSaved() has to tell how it went.
    void saveRequested(int save, const krtek::settings::DnsChange &change);

private:
    static constexpr qsizetype noField = -1;
    static constexpr qsizetype newAddress = -2;
    void openField(qsizetype field);
    void save(const QString &address);
    bool isSaving() const { return m_openSave != 0; }

    DnsOptions m_options;
    qsizetype m_field = noField;
    bool m_isInvalid = false;
    QString m_question;
    int m_lastSave = 0;
    int m_openSave = 0; // the one that the open field waits for, or 0
    // An address was added, and the settings with it have not arrived. The list stays open until then.
    bool m_isAwaited = false;
};

} // namespace krtek::settings

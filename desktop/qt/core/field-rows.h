// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QAbstractListModel>
#include <QList>
#include <QString>
#include <QStringList>

#include <functional>

namespace krtek {

// A text field in a list. Its id keeps the focus in place when another row is removed.
struct FieldRow {
    quint64 id = 0;
    QString text;

    bool operator==(const FieldRow &) const = default;
};

FieldRow createRow(const QString &text = {});

// Changes one row. More than one text, from pasting a list, adds rows after it.
QList<FieldRow> replaceRow(const QList<FieldRow> &rows, quint64 id, const QStringList &texts);

// Empty rows are only there to be typed in.
QStringList rowTexts(const QList<FieldRow> &rows);

// Splits pasted ranges, and leaves a single one exactly as typed.
QStringList splitRanges(const QString &input);

// What a field contains after pasting, with line breaks in the form \n and none at the ends.
QString textAfterPaste(const QString &text, const QString &pasted, int selectionStart,
                       int selectionEnd);

struct FieldNote {
    QString problem; // Takes the place of the hint.
    QString hint;

    bool operator==(const FieldNote &) const = default;
};

// The fields of a list of ranges, domains or names. There is always one to type in. The rows of the
// model stay the same objects while others come and go, and so do the fields on the screen.
class FieldRows : public QAbstractListModel {
    Q_OBJECT
    // Whether another field makes sense: each one has a text without a problem.
    Q_PROPERTY(bool canAdd READ canAdd NOTIFY canAddChanged FINAL)

public:
    enum Role { TextRole = Qt::UserRole + 1, ProblemRole, HintRole, RemovableRole };
    using Split = std::function<QStringList(const QString &text)>;
    using Describe = std::function<FieldNote(const QString &text)>;

    explicit FieldRows(QObject *parent = nullptr);

    // Several values that are typed or pasted into one field get a field each.
    void setSplit(Split split) { m_split = std::move(split); }
    // Has to be set again when anything but the text changes what is said about it.
    void setDescribe(Describe describe);
    void setTexts(const QStringList &texts);
    QStringList texts() const { return rowTexts(m_rows); }
    bool canAdd() const { return m_canAdd; }

    int rowCount(const QModelIndex &parent = {}) const override;
    QVariant data(const QModelIndex &index, int role) const override;
    QHash<int, QByteArray> roleNames() const override;

    Q_INVOKABLE void edit(int position, const QString &text);
    // A field drops line breaks, which would join a pasted list into one value.
    Q_INVOKABLE void paste(int position, const QString &pasted, int selectionStart,
                           int selectionEnd);
    Q_INVOKABLE void remove(int position);
    Q_INVOKABLE void add();

signals:
    void canAddChanged();
    // The user has changed something.
    void edited();
    // The field that has to get the focus now.
    void focusRequested(int position);

private:
    FieldNote describe(const FieldRow &row) const;
    bool isRemovable(int position) const;
    void insert(int position, const QList<FieldRow> &rows);
    void update();

    Split m_split;
    Describe m_describe;
    QList<FieldRow> m_rows;
    bool m_canAdd = false;
};

} // namespace krtek

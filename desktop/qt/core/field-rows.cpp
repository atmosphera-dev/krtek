// SPDX-License-Identifier: GPL-3.0-or-later
#include "field-rows.h"

#include <QRegularExpression>

#include <algorithm>

using namespace Qt::StringLiterals;

namespace krtek {

FieldRow createRow(const QString &text) {
    static quint64 lastId = 0;
    return {++lastId, text};
}

QList<FieldRow> replaceRow(const QList<FieldRow> &rows, quint64 id, const QStringList &texts) {
    QList<FieldRow> changed;
    for (const auto &row : rows) {
        if (row.id != id) {
            changed << row;
            continue;
        }
        changed << FieldRow{id, texts.value(0)};
        for (const auto &text : texts.mid(1))
            changed << createRow(text);
    }
    return changed;
}

QStringList rowTexts(const QList<FieldRow> &rows) {
    QStringList texts;
    for (const auto &row : rows) {
        if (!row.text.isEmpty())
            texts << row.text;
    }
    return texts;
}

QStringList splitRanges(const QString &input) {
    static const QRegularExpression separators(u"[,\n]"_s);
    if (!input.contains(separators))
        return {input};
    QStringList ranges;
    for (const auto &range : input.split(separators))
        ranges << range.trimmed();
    return ranges;
}

QString textAfterPaste(const QString &text, const QString &pasted, int selectionStart,
                       int selectionEnd) {
    static const QRegularExpression lineBreaks(u"[\r\n]+"_s);
    return text.first(selectionStart) + pasted.trimmed().replace(lineBreaks, u"\n"_s) +
           text.sliced(selectionEnd);
}

FieldRows::FieldRows(QObject *parent) : QAbstractListModel(parent), m_rows{createRow()} {}

void FieldRows::setDescribe(Describe describe) {
    m_describe = std::move(describe);
    update();
}

void FieldRows::setTexts(const QStringList &texts) {
    beginResetModel();
    m_rows.clear();
    for (const auto &text : texts)
        m_rows << createRow(text);
    if (m_rows.isEmpty())
        m_rows << createRow();
    endResetModel();
    update();
}

int FieldRows::rowCount(const QModelIndex &parent) const {
    return parent.isValid() ? 0 : static_cast<int>(m_rows.size());
}

QVariant FieldRows::data(const QModelIndex &index, int role) const {
    if (!checkIndex(index, CheckIndexOption::IndexIsValid))
        return {};
    const FieldRow &row = m_rows[index.row()];
    switch (role) {
    case TextRole:
        return row.text;
    case ProblemRole:
        return describe(row).problem;
    case HintRole:
        return describe(row).hint;
    case RemovableRole:
        return isRemovable(index.row());
    default:
        return {};
    }
}

QHash<int, QByteArray> FieldRows::roleNames() const {
    return {{TextRole, "text"},
            {ProblemRole, "problem"},
            {HintRole, "hint"},
            {RemovableRole, "removable"}};
}

void FieldRows::edit(int position, const QString &text) {
    if (position < 0 || position >= m_rows.size() || m_rows[position].text == text)
        return;
    const QStringList texts = m_split ? m_split(text) : QStringList{text};
    const auto changed = replaceRow(m_rows, m_rows[position].id, texts);
    m_rows[position] = changed[position];
    insert(position + 1, changed.sliced(position + 1, changed.size() - m_rows.size()));
    update();
    emit edited();
    if (texts.size() > 1)
        emit focusRequested(position + static_cast<int>(texts.size()) - 1);
}

void FieldRows::paste(int position, const QString &pasted, int selectionStart, int selectionEnd) {
    if (position >= 0 && position < m_rows.size())
        edit(position, textAfterPaste(m_rows[position].text, pasted, selectionStart, selectionEnd));
}

void FieldRows::remove(int position) {
    if (position < 0 || position >= m_rows.size() || !isRemovable(position))
        return;
    if (m_rows.size() == 1) {
        m_rows[0].text.clear();
    } else {
        beginRemoveRows({}, position, position);
        m_rows.removeAt(position);
        endRemoveRows();
    }
    update();
    emit edited();
    // Keyboard users go on with the field that takes its place.
    emit focusRequested(qMin(position, static_cast<int>(m_rows.size()) - 1));
}

void FieldRows::add() {
    if (!m_canAdd)
        return;
    insert(static_cast<int>(m_rows.size()), {createRow()});
    update();
    emit edited();
    emit focusRequested(static_cast<int>(m_rows.size()) - 1);
}

FieldNote FieldRows::describe(const FieldRow &row) const {
    return m_describe ? m_describe(row.text) : FieldNote{};
}

bool FieldRows::isRemovable(int position) const {
    return m_rows.size() > 1 || !m_rows[position].text.isEmpty();
}

void FieldRows::insert(int position, const QList<FieldRow> &rows) {
    if (rows.isEmpty())
        return;
    beginInsertRows({}, position, position + static_cast<int>(rows.size()) - 1);
    for (qsizetype i = 0; i < rows.size(); ++i)
        m_rows.insert(position + i, rows[i]);
    endInsertRows();
}

void FieldRows::update() {
    emit dataChanged(index(0), index(static_cast<int>(m_rows.size()) - 1));
    const bool canAdd = std::ranges::all_of(m_rows, [this](const FieldRow &row) {
        return !row.text.isEmpty() && describe(row).problem.isEmpty();
    });
    if (canAdd != m_canAdd) {
        m_canAdd = canAdd;
        emit canAddChanged();
    }
}

} // namespace krtek

// SPDX-License-Identifier: GPL-3.0-or-later
#include "select-state.h"

#include "list-keys.h"

#include <QTimerEvent>

#include <chrono>

using namespace Qt::StringLiterals;

namespace krtek::ui {

void SelectState::setOptions(const QVariantList &options) {
    m_options = options;
    emit changed();
}

void SelectState::setValue(const QVariant &value) {
    m_value = value;
    emit changed();
}

int SelectState::selected() const {
    for (int i = 0; i < m_options.size(); ++i) {
        if (m_options[i].toMap().value(u"value"_s) == m_value)
            return i;
    }
    return -1;
}

QStringList SelectState::texts() const {
    QStringList texts;
    for (const auto &option : m_options)
        texts << option.toMap().value(u"text"_s).toString();
    return texts;
}

QString SelectState::text() const {
    return texts().value(selected());
}

bool SelectState::press(int key, const QString &typed) {
    if (m_options.isEmpty())
        return false;
    if (const auto row = rowAfterKey(static_cast<Qt::Key>(key), selected(),
                                     static_cast<int>(m_options.size()), ListEnds::Stop)) {
        select(*row);
        return true;
    }
    if (typed.size() != 1 || !typed.front().isPrint())
        return false;
    m_search += typed;
    m_searchEnd.start(std::chrono::milliseconds(500), this);
    select(searchedOption(texts(), selected(), m_search));
    return true;
}

void SelectState::select(int index) {
    if (index >= 0 && index < m_options.size() && index != selected())
        emit chosen(m_options[index].toMap().value(u"value"_s));
}

void SelectState::timerEvent(QTimerEvent *event) {
    if (event->timerId() != m_searchEnd.timerId())
        return QObject::timerEvent(event);
    m_searchEnd.stop();
    m_search.clear();
}

} // namespace krtek::ui

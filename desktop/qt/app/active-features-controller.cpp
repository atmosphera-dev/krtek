// SPDX-License-Identifier: GPL-3.0-or-later
#include "active-features-controller.h"

using namespace Qt::StringLiterals;

namespace krtek::app {

ActiveFeaturesController::ActiveFeaturesController(Session &session) : m_session(session) {
    connect(&session.connection, &Connection::changed, this, &ActiveFeaturesController::update);
    connect(&session.catalog, &Catalog::languageChanged, this, &ActiveFeaturesController::refresh);
    update();
}

// Rows only change in place or come at the end, so the focus stays where it is.
void ActiveFeaturesController::update() {
    const auto rows = home::updateFeatureRows(m_rows, m_session.connection.state().features);
    const int before = int(m_rows.size());
    const int now = int(rows.size());
    if (now > before) {
        beginInsertRows({}, before, now - 1);
        m_rows = rows;
        endInsertRows();
    }
    m_rows = rows;
    refresh();
    if (before == 0 && now > 0)
        emit isEmptyChanged();
}

void ActiveFeaturesController::refresh() {
    if (!m_rows.isEmpty())
        emit dataChanged(index(0), index(int(m_rows.size()) - 1));
}

int ActiveFeaturesController::rowCount(const QModelIndex &parent) const {
    return parent.isValid() ? 0 : int(m_rows.size());
}

QVariant ActiveFeaturesController::data(const QModelIndex &index, int role) const {
    if (!checkIndex(index, CheckIndexOption::IndexIsValid))
        return {};
    const auto &row = m_rows.at(index.row());
    switch (role) {
    case NameRole:
        return home::featureName(row.feature, m_session.catalog);
    case ActiveRole:
        return row.active;
    default:
        return {};
    }
}

QHash<int, QByteArray> ActiveFeaturesController::roleNames() const {
    return {{NameRole, "name"_ba}, {ActiveRole, "active"_ba}};
}

void ActiveFeaturesController::open(int row) {
    const auto place = home::settingOf(m_rows.at(row).feature);
    m_session.navigation.push(place.route, {{u"row"_s, place.row}, {u"section"_s, place.section}},
                              PageTransition::Show);
}

} // namespace krtek::app

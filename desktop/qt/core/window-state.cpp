// SPDX-License-Identifier: GPL-3.0-or-later
#include "window-state.h"

#include <cmath>
#include <limits>

using namespace Qt::StringLiterals;

namespace krtek {
namespace {

std::optional<int> wholeNumber(const QJsonValue &value) {
    const double number = value.toDouble(std::numeric_limits<double>::quiet_NaN());
    // Also false for what is not a number.
    const bool isWhole =
        std::abs(number) <= std::numeric_limits<int>::max() / 2 && std::trunc(number) == number;
    return isWhole ? std::optional(static_cast<int>(number)) : std::nullopt;
}

} // namespace

WindowState readWindowState(const QJsonObject &contents) {
    const auto width = wholeNumber(contents.value(u"width"));
    const auto height = wholeNumber(contents.value(u"height"));
    if (!width || !height)
        return {};

    WindowState state{.size = QSize(*width, *height).expandedTo(smallestWindowSize)};
    const QJsonObject position = contents.value(u"position").toObject();
    const auto x = wholeNumber(position.value(u"x"));
    const auto y = wholeNumber(position.value(u"y"));
    if (x && y)
        state.position = QPoint(*x, *y);
    return state;
}

WindowStateStore::WindowStateStore(const QString &path) : m_file(path) {
    if (m_file.read() == PreferencesFile::State::Read)
        m_state = readWindowState(m_file.contents());
}

void WindowStateStore::save(const WindowState &state) {
    const auto position = state.position ? state.position : m_state.position;
    m_state = {.size = state.size, .position = position};
    QJsonObject contents{{u"width"_s, state.size.width()}, {u"height"_s, state.size.height()}};
    if (position)
        contents.insert(u"position"_s,
                        QJsonObject{{u"x"_s, position->x()}, {u"y"_s, position->y()}});
    m_file.write(contents);
}

} // namespace krtek

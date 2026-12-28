// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <utility>
#include <variant>

namespace krtek {

// The value of a call that has nothing to say but that it worked.
struct Done {
    bool operator==(const Done &) const = default;
};

// What a call gave: a value, or why there is none.
template <typename Value, typename Error> class Result {
public:
    Result(Value value) : m_content(std::in_place_index<0>, std::move(value)) {}
    Result(Error error) : m_content(std::in_place_index<1>, std::move(error)) {}

    bool isOk() const { return m_content.index() == 0; }
    explicit operator bool() const { return isOk(); }

    // Only one of them is there: ask isOk() first.
    const Value &value() const { return std::get<0>(m_content); }
    const Error &error() const { return std::get<1>(m_content); }

    bool operator==(const Result &) const = default;

private:
    std::variant<Value, Error> m_content;
};

} // namespace krtek

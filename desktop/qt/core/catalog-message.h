// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

namespace krtek {

// An English text and the context that it has in messages.pot. Only `translatable` makes one, with
// both written out, so that tests/check-texts.py finds every text of the program.
class Message {
public:
    constexpr const char *context() const { return m_context; }
    constexpr const char *id() const { return m_id; }

private:
    constexpr Message(const char *context, const char *id) : m_context(context), m_id(id) {}
    friend constexpr Message translatable(const char *context, const char *id);

    const char *m_context;
    const char *m_id;
};

// A text with a form for one and a form for more.
class PluralMessage {
public:
    constexpr const char *context() const { return m_context; }
    constexpr const char *one() const { return m_one; }
    constexpr const char *many() const { return m_many; }

private:
    constexpr PluralMessage(const char *context, const char *one, const char *many)
        : m_context(context), m_one(one), m_many(many) {}
    friend constexpr PluralMessage translatablePlural(const char *context, const char *one,
                                                      const char *many);

    const char *m_context;
    const char *m_one;
    const char *m_many;
};

// The context is empty for a text that has none.
constexpr Message translatable(const char *context, const char *id) {
    return {context, id};
}

constexpr PluralMessage translatablePlural(const char *context, const char *one, const char *many) {
    return {context, one, many};
}

} // namespace krtek

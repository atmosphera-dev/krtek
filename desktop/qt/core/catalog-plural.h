// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QStringView>

#include <optional>
#include <vector>

namespace krtek {

// Which form of a text belongs to a number. It is the C expression of "Plural-Forms" in a .po file.
class PluralRule {
public:
    // The rule of English: one or many.
    PluralRule();
    // Reads "nplurals=2; plural=(n != 1);".
    static std::optional<PluralRule> parse(QStringView header);

    // Always one of the forms that exist.
    int form(qint64 number) const;

private:
    friend class PluralParser;
    enum class Operation {
        Number,
        Count,
        Not,
        Multiply,
        Divide,
        Remainder,
        Add,
        Subtract,
        Less,
        LessOrEqual,
        Greater,
        GreaterOrEqual,
        Equal,
        NotEqual,
        And,
        Or,
        Choose,
    };
    // The operands are places in m_nodes, and always before the node that uses them.
    struct Node {
        Operation operation;
        qint64 number = 0;
        int first = 0;
        int second = 0;
        int third = 0;
    };

    qint64 evaluate(int node, qint64 number) const;

    std::vector<Node> m_nodes;
    int m_formCount = 2;
};

} // namespace krtek

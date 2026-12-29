// SPDX-License-Identifier: GPL-3.0-or-later
#include "catalog-plural.h"

#include <QRegularExpression>

#include <algorithm>
#include <array>
#include <utility>

using namespace Qt::StringLiterals;

namespace krtek {

// Reads an expression with the precedence of C. Each function returns the place of its node.
class PluralParser {
public:
    using Operation = PluralRule::Operation;

    explicit PluralParser(QStringView text) : m_text(text) {}

    std::optional<std::vector<PluralRule::Node>> parse() {
        choice();
        skipSpaces();
        if (m_failed || !m_text.isEmpty())
            return std::nullopt;
        return std::move(m_nodes);
    }

private:
    struct Operator {
        QLatin1StringView sign;
        Operation operation;
    };
    using Level = std::vector<Operator>;

    // From the weakest to the strongest. A longer sign is before one that it starts with.
    static const std::array<Level, 6> &levels() {
        static const std::array<Level, 6> all{
            Level{{"||"_L1, Operation::Or}},
            Level{{"&&"_L1, Operation::And}},
            Level{{"=="_L1, Operation::Equal}, {"!="_L1, Operation::NotEqual}},
            Level{{"<="_L1, Operation::LessOrEqual},
                  {">="_L1, Operation::GreaterOrEqual},
                  {"<"_L1, Operation::Less},
                  {">"_L1, Operation::Greater}},
            Level{{"+"_L1, Operation::Add}, {"-"_L1, Operation::Subtract}},
            Level{{"*"_L1, Operation::Multiply},
                  {"/"_L1, Operation::Divide},
                  {"%"_L1, Operation::Remainder}},
        };
        return all;
    }

    int choice() {
        int result = binary(0);
        if (take("?"_L1)) {
            const int yes = choice();
            expect(":"_L1);
            const int no = choice();
            result =
                add({.operation = Operation::Choose, .first = result, .second = yes, .third = no});
        }
        return result;
    }

    int binary(std::size_t level) {
        if (level == levels().size())
            return value();
        int result = binary(level + 1);
        while (const auto operation = takeOperator(levels()[level])) {
            const int right = binary(level + 1);
            result = add({.operation = *operation, .first = result, .second = right});
        }
        return result;
    }

    int value() {
        // Far more than any language needs. It keeps a broken file from using up the stack.
        constexpr int deepest = 100;
        if (m_depth == deepest) {
            m_failed = true;
            return 0;
        }
        ++m_depth;
        const int result = valueInside();
        --m_depth;
        return result;
    }

    int valueInside() {
        if (take("!"_L1)) {
            const int operand = value();
            return add({.operation = Operation::Not, .first = operand});
        }
        if (take("("_L1)) {
            const int inside = choice();
            expect(")"_L1);
            return inside;
        }
        if (take("n"_L1))
            return add({.operation = Operation::Count});
        return number();
    }

    int number() {
        skipSpaces();
        qsizetype length = 0;
        while (length < m_text.size() && m_text[length] >= u'0' && m_text[length] <= u'9')
            ++length;
        bool isNumber = false;
        const qint64 parsed = m_text.first(length).toLongLong(&isNumber);
        m_failed |= !isNumber;
        m_text.slice(length);
        return add({.operation = Operation::Number, .number = parsed});
    }

    std::optional<Operation> takeOperator(const Level &level) {
        for (const auto &[sign, operation] : level) {
            if (take(sign))
                return operation;
        }
        return std::nullopt;
    }

    bool take(QLatin1StringView sign) {
        skipSpaces();
        if (m_failed || !m_text.startsWith(sign))
            return false;
        m_text.slice(sign.size());
        return true;
    }

    void expect(QLatin1StringView sign) { m_failed |= !take(sign); }
    void skipSpaces() { m_text = m_text.trimmed(); }

    int add(PluralRule::Node node) {
        m_nodes.push_back(node);
        return static_cast<int>(m_nodes.size()) - 1;
    }

    QStringView m_text;
    std::vector<PluralRule::Node> m_nodes;
    int m_depth = 0;
    bool m_failed = false;
};

PluralRule::PluralRule() : m_nodes(*PluralParser(u"n != 1").parse()) {}

std::optional<PluralRule> PluralRule::parse(QStringView header) {
    static const QRegularExpression pattern(
        uR"(^\s*nplurals\s*=\s*([1-9])\s*;\s*plural\s*=([^;]+);?\s*$)"_s);
    const auto match = pattern.matchView(header);
    if (!match.hasMatch())
        return std::nullopt;
    auto nodes = PluralParser(match.capturedView(2)).parse();
    if (!nodes)
        return std::nullopt;

    PluralRule rule;
    rule.m_formCount = match.capturedView(1).toInt();
    rule.m_nodes = std::move(*nodes);
    return rule;
}

int PluralRule::form(qint64 number) const {
    const qint64 form = evaluate(static_cast<int>(m_nodes.size()) - 1, qAbs(number));
    return static_cast<int>(std::clamp<qint64>(form, 0, m_formCount - 1));
}

qint64 PluralRule::evaluate(int place, qint64 number) const {
    const Node &node = m_nodes[static_cast<std::size_t>(place)];
    const auto first = [&] { return evaluate(node.first, number); };
    const auto second = [&] { return evaluate(node.second, number); };

    switch (node.operation) {
    case Operation::Number:
        return node.number;
    case Operation::Count:
        return number;
    case Operation::Not:
        return !first();
    case Operation::Multiply:
        return first() * second();
    case Operation::Divide: {
        const qint64 divisor = second();
        return divisor == 0 ? 0 : first() / divisor;
    }
    case Operation::Remainder: {
        const qint64 divisor = second();
        return divisor == 0 ? 0 : first() % divisor;
    }
    case Operation::Add:
        return first() + second();
    case Operation::Subtract:
        return first() - second();
    case Operation::Less:
        return first() < second();
    case Operation::LessOrEqual:
        return first() <= second();
    case Operation::Greater:
        return first() > second();
    case Operation::GreaterOrEqual:
        return first() >= second();
    case Operation::Equal:
        return first() == second();
    case Operation::NotEqual:
        return first() != second();
    case Operation::And:
        return first() && second();
    case Operation::Or:
        return first() || second();
    case Operation::Choose:
        return first() ? second() : evaluate(node.third, number);
    }
    Q_UNREACHABLE_RETURN(0);
}

} // namespace krtek

// SPDX-License-Identifier: GPL-3.0-or-later
#include "catalog-format.h"

#include <QRegularExpression>

using namespace Qt::StringLiterals;

namespace krtek {
namespace {

// Remembers how many arguments were used, for a text that is filled in piece by piece.
class Formatter {
public:
    explicit Formatter(const TextArguments &arguments) : m_arguments(arguments) {}

    QString format(const QString &text) {
        static const QRegularExpression place(uR"(%(?:%|(?:\(([A-Za-z0-9_]+)\))?([sd])))"_s);
        if (m_arguments.isEmpty())
            return text;

        QString result;
        qsizetype end = 0;
        for (const auto &match : place.globalMatch(text)) {
            result += QStringView(text).sliced(end, match.capturedStart() - end);
            result += match.captured() == u"%%" ? u"%"_s : argument(match);
            end = match.capturedEnd();
        }
        result += QStringView(text).sliced(end);
        return result;
    }

private:
    QString argument(const QRegularExpressionMatch &place) {
        const QVariant value = place.hasCaptured(1) ? m_arguments.named.value(place.captured(1))
                                                    : m_arguments.inOrder.value(m_used++);
        if (!value.isValid())
            return place.captured();
        return place.capturedView(2) == u"d" ? QString::number(wholeNumber(value))
                                             : value.toString();
    }

    static qint64 wholeNumber(const QVariant &value) {
        return value.typeId() == QMetaType::Double ? static_cast<qint64>(value.toDouble())
                                                   : value.toLongLong();
    }

    const TextArguments &m_arguments;
    qsizetype m_used = 0;
};

QString withMarkup(const QString &tag, const QString &content) {
    if (tag == u"em")
        return u"<font color=\"%1\"><b>%2</b></font>"_s.arg(QLatin1StringView(emphasisColor),
                                                            content);
    if (tag == u"a")
        return u"<a href=\"a\"><b>"_s + content + u"</b></a>"_s;
    return u"<b>"_s + content + u"</b>"_s;
}

QString escaped(const QString &text) {
    return text.toHtmlEscaped().replace(u'\n', u"<br>"_s);
}

} // namespace

QString formatText(const QString &text, const TextArguments &arguments) {
    return Formatter(arguments).format(text);
}

QString formatStyledText(const QString &text, const TextArguments &arguments) {
    static const QRegularExpression marked(u"<(b|em|a)>(.*?)</\\1>"_s);
    Formatter formatter(arguments);
    QString result;
    qsizetype end = 0;
    for (const auto &match : marked.globalMatch(text)) {
        result += escaped(formatter.format(text.sliced(end, match.capturedStart() - end)));
        result += withMarkup(match.captured(1), escaped(formatter.format(match.captured(2))));
        end = match.capturedEnd();
    }
    return result + escaped(formatter.format(text.sliced(end)));
}

QString emphasizeBold(QString styled) {
    return styled
        .replace(u"<b>"_s, u"<font color=\"%1\"><b>"_s.arg(QLatin1StringView(emphasisColor)))
        .replace(u"</b>"_s, u"</b></font>"_s);
}

} // namespace krtek

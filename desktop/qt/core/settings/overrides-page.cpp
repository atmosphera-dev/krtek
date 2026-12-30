// SPDX-License-Identifier: GPL-3.0-or-later
#include "settings/overrides-page.h"

using namespace Qt::StringLiterals;

namespace krtek::settings {
namespace {

QString titleOf(bool hasOverrides, const std::optional<ImportResult> &result,
                const Catalog &catalog) {
    if (result && result->worked)
        return catalog.text(translatable("settings-import", "IMPORT SUCCESSFUL"));
    if (hasOverrides && !result)
        return catalog.text(translatable("settings-import", "OVERRIDES ACTIVE"));
    return catalog.text(translatable("settings-import", "NO OVERRIDES IMPORTED"));
}

QString helpFor(const ImportResult &result, const Catalog &catalog) {
    if (result.fileName.isEmpty())
        return result.worked
                   ? catalog.text(
                         translatable("settings-import",
                                      "Import of text was successful, overrides are now active."))
                   : catalog.text(translatable(
                         "settings-import", "Import of text was unsuccessful, please try again."));
    const TextArguments file(QVariantMap{{u"fileName"_s, result.fileName}});
    return result.worked
               ? catalog.text(
                     translatable(
                         "settings-import",
                         "Import of file %(fileName)s was successful, overrides are now active."),
                     file)
               : catalog.text(
                     translatable(
                         "settings-import",
                         "Import of file %(fileName)s was unsuccessful, please try again."),
                     file);
}

} // namespace

QString OverridesPage::iconName() const {
    if (failed())
        return u"error"_s;
    return worked || canClear ? u"check"_s : u"storage"_s;
}

OverridesPage overridesPage(bool hasOverrides, const std::optional<ImportResult> &result,
                            const Catalog &catalog) {
    return {.title = titleOf(hasOverrides, result, catalog),
            .help = result ? helpFor(*result, catalog) : QString(),
            .hasResult = result.has_value(),
            .worked = result && result->worked,
            .canClear = hasOverrides};
}

} // namespace krtek::settings

// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "editor-controller.h"
#include "rule-form.h"

namespace krtek::app {

// "Add rule", and "Edit rule" for a page with the argument `id`.
class RuleController : public EditorController {
    Q_OBJECT
    QML_ELEMENT
    QML_UNCREATABLE("C++ makes it")
    Q_PROPERTY(bool isNew READ isNew CONSTANT)
    Q_PROPERTY(krtek::app::RuleForm *form READ form CONSTANT)

public:
    RuleController(Session &session, const PageEntry &entry);

    bool isNew() const { return m_isNew; }
    RuleForm *form() { return &m_form; }

    Q_INVOKABLE void save() override;

private:
    void update();

    const bool m_isNew;
    RuleForm m_form;
};

} // namespace krtek::app

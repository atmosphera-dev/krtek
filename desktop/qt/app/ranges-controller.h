// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "editor-controller.h"

namespace krtek::app {

// "Edit routed ranges"
class RangesController : public EditorController {
    Q_OBJECT
    QML_ELEMENT
    QML_UNCREATABLE("C++ makes it")
    Q_PROPERTY(krtek::FieldRows *ranges READ ranges CONSTANT)
    // From the profile. They can't be selected. After a conflict it can be another tunnel.
    Q_PROPERTY(QStringList defaultRoutes READ defaultRoutes NOTIFY editorChanged)

public:
    explicit RangesController(Session &session);

    FieldRows *ranges() { return m_editor ? &m_editor->ranges() : &m_none; }
    QStringList defaultRoutes() const;

    Q_INVOKABLE void save() override;

private:
    void update();

    std::unique_ptr<networks::RangesEditor> m_editor;
    FieldRows m_none;
};

} // namespace krtek::app

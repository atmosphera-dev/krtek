// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "editor-controller.h"
#include "split-dns-form.h"

namespace krtek::app {

// One open editor of split DNS with its fields, for the pages that have one.
class SplitDnsEditing : public QObject {
    Q_OBJECT

public:
    SplitDnsEditing(Session &session, SplitDnsForm &form, const networks::Policy &opened,
                    const networks::SplitDnsEdit &edit);

    networks::SplitDnsEditor &editor() { return m_editor; }

signals:
    void changed();

private:
    void update();

    Session &m_session;
    SplitDnsForm &m_form;
    networks::SplitDnsEditor m_editor;
};

} // namespace krtek::app

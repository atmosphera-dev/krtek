// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "drawn-item.h"
#include "mascot.h"

#include <QBasicTimer>
#include <QElapsedTimer>

namespace krtek::ui {

// The names of the pictures for QML, as `Mole.Both`.
struct MoleNames {
    Q_GADGET
    QML_FOREIGN_NAMESPACE(krtek::mascot)
    QML_NAMED_ELEMENT(Mole)
};

// The mole. When it gets another picture, a soft edge wipes over the old one. While `established` and
// `destination` differ, something connects, and the wipe is repeated.
class Mascot : public DrawnItem {
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(krtek::mascot::Picture established READ established WRITE setEstablished NOTIFY
                   stateChanged FINAL)
    Q_PROPERTY(krtek::mascot::Picture destination READ destination WRITE setDestination NOTIFY
                   stateChanged FINAL)
    Q_PROPERTY(bool reducedMotion READ reducedMotion WRITE setReducedMotion NOTIFY
                   reducedMotionChanged FINAL)
    // From 0 to 1, where nothing moves.
    Q_PROPERTY(qreal progress READ progress NOTIFY progressChanged FINAL)

public:
    explicit Mascot(QQuickItem *parent = nullptr);

    mascot::Picture established() const { return m_state.established; }
    void setEstablished(mascot::Picture picture);
    mascot::Picture destination() const { return m_state.destination; }
    void setDestination(mascot::Picture picture);
    bool reducedMotion() const { return m_reducedMotion; }
    void setReducedMotion(bool reducedMotion);
    qreal progress() const { return m_wipe.progress(); }

    QImage draw(QSize pixels, qreal scale) const override;

signals:
    void stateChanged();
    void reducedMotionChanged();
    void progressChanged();

protected:
    void componentComplete() override;
    void updatePolish() override;
    void timerEvent(QTimerEvent *event) override;
    void itemChange(ItemChange change, const ItemChangeData &data) override;

private:
    void changeState(const mascot::State &state);
    void showProgress();
    void watchWindow(QQuickWindow *window);
    void runTimer();

    mascot::State m_state;
    mascot::Wipe m_wipe;
    bool m_reducedMotion = false;
    QMetaObject::Connection m_windowVisible;
    QBasicTimer m_timer;
    QElapsedTimer m_sinceLastStep;
};

} // namespace krtek::ui

// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "app-info.h"
#include "tray-menu.h"

#include <QDBusConnection>
#include <QDBusObjectPath>
#include <QDBusServiceWatcher>

namespace krtek::app {

// An icon in the tray (StatusNotifierItem). It announces itself to the panel, also to one that starts
// later or again. Without a panel nothing happens.
class TrayItem : public QObject {
    Q_OBJECT
    Q_CLASSINFO("D-Bus Interface", "org.kde.StatusNotifierItem")
    Q_PROPERTY(QString Category READ category CONSTANT)
    Q_PROPERTY(QString Id READ id CONSTANT)
    Q_PROPERTY(QString Title READ title CONSTANT)
    Q_PROPERTY(QString Status READ status CONSTANT)
    Q_PROPERTY(int WindowId READ windowId CONSTANT)
    Q_PROPERTY(QString IconThemePath READ nothing CONSTANT)
    Q_PROPERTY(QString IconName READ nothing CONSTANT)
    Q_PROPERTY(krtek::app::TrayImages IconPixmap READ images)
    Q_PROPERTY(QString OverlayIconName READ nothing CONSTANT)
    Q_PROPERTY(krtek::app::TrayImages OverlayIconPixmap READ noImages CONSTANT)
    Q_PROPERTY(QString AttentionIconName READ nothing CONSTANT)
    Q_PROPERTY(krtek::app::TrayImages AttentionIconPixmap READ noImages CONSTANT)
    Q_PROPERTY(QString AttentionMovieName READ nothing CONSTANT)
    Q_PROPERTY(krtek::app::TrayTooltip ToolTip READ tooltip)
    Q_PROPERTY(bool ItemIsMenu READ itemIsMenu CONSTANT)
    Q_PROPERTY(QDBusObjectPath Menu READ menuPath CONSTANT)

public:
    explicit TrayItem(const QDBusConnection &bus, QObject *parent = nullptr);
    ~TrayItem() override;

    // In all sizes that there are.
    void setImages(const TrayImages &images);
    void setTooltip(const QString &text);
    TrayMenu &menu() { return m_menu; }

    QString category() const { return QStringLiteral("ApplicationStatus"); }
    QString id() const { return QString::fromLatin1(appId); }
    QString title() const { return productName(); }
    QString status() const { return QStringLiteral("Active"); }
    int windowId() const { return 0; }
    QString nothing() const { return {}; }
    TrayImages images() const { return m_images; }
    TrayImages noImages() const { return {}; }
    TrayTooltip tooltip() const { return {{}, {}, m_tooltip, {}}; }
    bool itemIsMenu() const { return false; }
    QDBusObjectPath menuPath() const;

public slots:
    Q_SCRIPTABLE void Activate(int x, int y);
    Q_SCRIPTABLE void SecondaryActivate(int x, int y);
    // The panel draws the menu itself.
    Q_SCRIPTABLE void ContextMenu(int, int) {}
    Q_SCRIPTABLE void Scroll(int, const QString &) {}
    // Comes just before a click, from panels on Wayland.
    Q_SCRIPTABLE void ProvideXdgActivationToken(const QString &token);

signals:
    Q_SCRIPTABLE void NewIcon();
    Q_SCRIPTABLE void NewToolTip();

    // With what a window needs to come to the front, or empty.
    void clicked(const QString &activationToken);

private:
    void announce();

    QDBusConnection m_bus;
    QDBusServiceWatcher m_panel;
    TrayMenu m_menu;
    TrayImages m_images;
    QString m_tooltip;
    QString m_activationToken;
};

} // namespace krtek::app

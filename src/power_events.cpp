#include "power_monitor.h"
#include <QDBusConnection>
#include <QDBusConnectionInterface>
#include <QDBusServiceWatcher>

PowerEvents::PowerEvents(bool power) {
    auto bus = QDBusConnection::systemBus();
    m_settle.setSingleShot(true);
    bus.connect("org.freedesktop.login1", "/org/freedesktop/login1", "org.freedesktop.login1.Manager",
                "PrepareForSleep", this, SLOT(resumed(bool)));
    if (!power) return;
    const QString service = "org.freedesktop.UPower";
    auto *watcher = new QDBusServiceWatcher(service, bus, QDBusServiceWatcher::WatchForOwnerChange, this);
    connect(watcher, &QDBusServiceWatcher::serviceOwnerChanged, this,
            [this](const QString &, const QString &, const QString &owner) {
                m_connected = !owner.isEmpty();
                supplyChanged();
            });
    connect(&m_settle, &QTimer::timeout, this, &PowerEvents::changed);
    m_connected = bus.isConnected() && bus.interface()->isServiceRegistered(service).value();
    for (const auto &path : {"/org/freedesktop/UPower", "/org/freedesktop/UPower/devices/DisplayDevice",
                             "/org/freedesktop/UPower/devices/line_power_AC"}) {
        bus.connect(service, path, "org.freedesktop.DBus.Properties", "PropertiesChanged", this,
                    SLOT(propertiesChanged(QString, QVariantMap, QStringList)));
    }
}

void PowerEvents::propertiesChanged(const QString &, const QVariantMap &values,
                                    const QStringList &invalidated) {
    // Ignore time-to-empty and energy-rate updates. They do not change the
    // brightness policy and can arrive much more often than battery levels.
    for (const auto &key : {"Online", "OnBattery", "Percentage", "State", "IsPresent"}) {
        if (values.contains(key) || invalidated.contains(key)) {
            supplyChanged();
            return;
        }
    }
}

void PowerEvents::supplyChanged() { m_settle.start(250); }
void PowerEvents::resumed(bool sleeping) {
    m_settle.stop();
    emit preparing(sleeping);
}

void PowerEvents::sessionProperties(const QString &interface, const QVariantMap &values,
                                    const QStringList &) {
    if (interface == "org.freedesktop.login1.Session" && values.contains("LockedHint"))
        emit lockChanged(values.value("LockedHint").toBool());
}

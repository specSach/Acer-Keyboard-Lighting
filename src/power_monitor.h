#pragma once

#include <QObject>
#include <QTimer>
#include <QVariantMap>

class PowerEvents : public QObject {
    Q_OBJECT
    Q_PROPERTY(bool connected READ connected NOTIFY changed)
public:
    explicit PowerEvents(bool power = true);
    bool connected() const { return m_connected; }

signals:
    void changed();
    void updateFinished(bool ok);
    void preparing(bool sleep);
    void shuttingDown(bool active);
    void lockChanged(bool locked);

private slots:
    void shutdownRequested(bool active) { emit shuttingDown(active); }
    void propertiesChanged(const QString &interface, const QVariantMap &values, const QStringList &invalidated);
    void supplyChanged();
    void resumed(bool sleeping);
    void sessionProperties(const QString &,const QVariantMap &,const QStringList &);

private:
    bool m_connected = false;
    QTimer m_settle;
};

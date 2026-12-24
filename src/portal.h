#pragma once

#include <QDBusPendingCallWatcher>
#include <QVariantMap>

class FilePicker : public QObject {
    Q_OBJECT
public:
    Q_INVOKABLE virtual void choose(bool save, const QString &title) = 0;
signals:
    void selected(bool save, QString file);
    void failed();
};

class Portal final : public FilePicker {
    Q_OBJECT
public:
    ~Portal() override;
    void choose(bool save, const QString &title) override;
private slots:
    void response(uint code, const QVariantMap &data);
private:
    void clear(bool cancel);
    bool subscribe(const QString &path);
    QString path;
    bool saving = false;
    QDBusPendingCallWatcher *pending = nullptr;
};

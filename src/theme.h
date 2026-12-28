#pragma once

#include <QFileSystemWatcher>
#include <QJsonObject>
#include <QObject>
#include <QProcess>
#include <QTimer>
#include <QTranslator>
#include <QLocalSocket>

class Theme : public QObject {
    Q_OBJECT
    Q_PROPERTY(QString accent MEMBER m_accent NOTIFY changed)
    Q_PROPERTY(QString background MEMBER m_background NOTIFY changed)
    Q_PROPERTY(QString foreground MEMBER m_foreground NOTIFY changed)
    Q_PROPERTY(bool light MEMBER m_light NOTIFY changed)
    Q_PROPERTY(int radius MEMBER m_radius NOTIFY changed)

public:
    explicit Theme(QObject *parent = nullptr);
    Q_INVOKABLE void selectAppearance(const QString &style);

signals:
    void changed();
    void profileChanged();
    void wallpaperChanged();

private:
    void reload();
    QString m_style = "omarchy";
    QString m_accent = "#FFD60A";
    QString m_background = "#161719";
    QString m_foreground = "#eeeeee";
    QString m_wallpaperKey;
    bool m_light = false;
    bool m_sessionChanged = false;
    int m_radius = 0;
    QFileSystemWatcher m_watcher;
    QFileSystemWatcher m_profileWatcher;
    QTimer m_debounce;
    QLocalSocket m_events;
    QProcess m_hyprctl;
};

class Locale : public QTranslator {
    Q_OBJECT
    Q_PROPERTY(bool rtl READ rtl NOTIFY changed)
    Q_PROPERTY(QString language MEMBER m_language NOTIFY changed)

public:
    explicit Locale(QObject *parent = nullptr);
    bool isEmpty() const override { return false; }
    bool rtl() const { return m_rtl; }
    Q_INVOKABLE QString number(int value) const;
    Q_INVOKABLE void select(const QString &preference);
    Q_INVOKABLE void copy(const QString &text);
    Q_INVOKABLE void pick();
    QString translate(const char *context, const char *source, const char *comment = nullptr,
                      int count = -1) const override;

signals:
    void changed();
    void picked(const QString &hex);
    void pickerFailed();

private:
    void reload();
    bool m_rtl = false;
    QString m_language;
    QString m_preference = "system";
    QJsonObject m_catalog;
    QProcess m_picker;
    QFileSystemWatcher m_watcher;
};

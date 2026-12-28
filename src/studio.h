#pragma once

#include <QFutureWatcher>
#include <QQuickImageProvider>
#include <QUrl>

class PaletteStudio final : public QQuickImageProvider {
    Q_OBJECT
    Q_PROPERTY(bool loading READ loading NOTIFY changed)
    Q_PROPERTY(QString error READ error NOTIFY changed)
    Q_PROPERTY(QString file READ file NOTIFY changed)
    Q_PROPERTY(QStringList colors READ colors NOTIFY changed)
    Q_PROPERTY(QString source READ source NOTIFY changed)
public:
    PaletteStudio();
    ~PaletteStudio() override;
    Q_INVOKABLE void load(const QString &path);
    Q_INVOKABLE void dropFile(const QUrl &file) {
        if (file.isLocalFile() && file.host().isEmpty()) load(file.toLocalFile());
    }
    Q_INVOKABLE void clear();
    bool loading() const { return pending; }
    QString error() const { return current.error; }
    QString file() const { return current.name; }
    QStringList colors() const { return current.colors; }
    QString source() const;
    QImage requestImage(const QString &id, QSize *size, const QSize &) override;
signals:
    void changed();
private:
    struct Result {
        QImage preview;
        QStringList colors;
        QString name;
        QString error;
    };
    static Result decode(const QString &path);
    Result current;
    QFutureWatcher<Result> *pending = nullptr;
    unsigned revision = 0;
};

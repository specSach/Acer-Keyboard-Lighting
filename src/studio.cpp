#include "studio.h"
#include <QFileInfo>
#include <QImageReader>
#include <QtConcurrent/QtConcurrentRun>
#include <QtQml/qqmlregistration.h>
#include "acer-kbd/src/controller.cxxqt.h"

PaletteStudio::PaletteStudio() : QQuickImageProvider(QQuickImageProvider::Image) {}

PaletteStudio::~PaletteStudio() {
    if (pending)
        pending->waitForFinished();
}

namespace {
QSize fit(QSize size, int limit) {
    if (size.width() <= limit && size.height() <= limit)
        return size;
    return size.scaled(limit, limit, Qt::KeepAspectRatio).expandedTo(QSize(1, 1));
}
}

PaletteStudio::Result PaletteStudio::decode(const QString &path) {
    Result result;
    result.error = "read";
    const QFileInfo info(path);
    if (!info.isAbsolute() || !info.isFile() || info.size() <= 0)
        return result;
    if (info.size() > 32 * 1024 * 1024) {
        result.error = "size";
        return result;
    }
    QFile file(path);
    if (!file.open(QIODevice::ReadOnly))
        return result;
    const auto magic = file.peek(12);
    QByteArray format;
    if (magic.startsWith("\x89PNG\r\n\x1a\n"))
        format = "png";
    else if (magic.startsWith("\xff\xd8\xff"))
        format = "jpeg";
    else if (magic.startsWith("RIFF") && magic.mid(8) == "WEBP")
        format = "webp";
    else
        return result;
    QImageReader reader(&file, format);
    reader.setAutoDetectImageFormat(false);
    reader.setAutoTransform(true);
    const QSize size = reader.size();
    if (size.isEmpty())
        return result;
    if (size.width() > 16384 || size.height() > 16384 ||
        qint64(size.width()) * size.height() > 24000000) {
        result.error = "size";
        return result;
    }
    // Let codecs such as JPEG downsample during decode. Only the small
    // thumbnail crosses into the GUI; it also supplies the color samples.
    reader.setScaledSize(fit(size, 512));
    auto image = reader.read();
    if (image.isNull())
        return result;
    const auto sample = image.scaled(fit(image.size(), 128), Qt::IgnoreAspectRatio,
                                     Qt::FastTransformation).convertToFormat(QImage::Format_RGBA8888);
    const auto pixels = rust::Slice<const uint8_t>(sample.constBits(), sample.sizeInBytes());
    for (auto rgb : studio_colors(pixels))
        result.colors.append(QColor::fromRgb(rgb).name());
    if (result.colors.isEmpty()) {
        result.error = "empty";
        return result;
    }
    result.preview = image.convertToFormat(QImage::Format_ARGB32_Premultiplied);
    result.name = info.fileName();
    result.error.clear();
    return result;
}

void PaletteStudio::load(const QString &path) {
    if (pending)
        return;
    current = {};
    pending = new QFutureWatcher<Result>(this);
    connect(pending, &QFutureWatcher<Result>::finished, this, [this] {
        current = pending->result();
        pending->deleteLater();
        pending = nullptr;
        ++revision;
        emit changed();
    });
    pending->setFuture(QtConcurrent::run(decode, path));
    emit changed();
}

void PaletteStudio::clear() {
    if (pending)
        return;
    current = {};
    emit changed();
}

QString PaletteStudio::source() const {
    return current.preview.isNull() ? QString() : "image://studio/" + QString::number(revision);
}

// Synchronous, uncached QML Image: return a shared copy, never reopen the file.
QImage PaletteStudio::requestImage(const QString &id, QSize *size, const QSize &) {
    if (id != QString::number(revision))
        return {};
    if (size)
        *size = current.preview.size();
    return current.preview;
}

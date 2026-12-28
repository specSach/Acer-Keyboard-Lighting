// Watching the Omarchy theme follows Omacut (MIT, David Heinemeier Hansson).
#include "theme.h"

#include <QCoreApplication>
#include <QGuiApplication>
#include <QClipboard>
#include <QColor>
#include <QDir>
#include <QDateTime>
#include <QFile>
#include <QFileInfo>
#include <QJsonDocument>
#include <QLocale>
#include <QRegularExpression>
#include <QStandardPaths>
#include <QStyleHints>
#include <sys/stat.h>

namespace {
QByteArray contents(const QString &path) {
    QFile file(path);
    return file.open(QIODevice::ReadOnly) ? file.readAll() : QByteArray();
}

void watch(QFileSystemWatcher &watcher, const QStringList &paths) {
    auto current = watcher.files() + watcher.directories();
    for (const auto &path : paths) {
        if (QFileInfo::exists(path) && !current.removeOne(path))
            watcher.addPath(path);
    }
    if (!current.isEmpty())
        watcher.removePaths(current);
}
}

Theme::Theme(QObject *parent) : QObject(parent) {
    connect(QGuiApplication::styleHints(), &QStyleHints::colorSchemeChanged, this, [this] {
        if (m_style == "system") reload();
    });
    const auto config = QStandardPaths::writableLocation(QStandardPaths::GenericConfigLocation);
    const auto profileDir = config + "/acer-kbd";
    const auto runtimeDir = QStandardPaths::writableLocation(QStandardPaths::RuntimeLocation) + "/acer-kbd";
    // Atomic saves replace the inode, so watch the containing directory.
    auto watchProfile = [this, config, profileDir, runtimeDir] {
        watch(m_profileWatcher, {QFileInfo::exists(profileDir) ? profileDir : config, runtimeDir});
    };
    watchProfile();
    // Atomic saves produce several directory events, including temporary
    // files and interface-only edits. Reload once, only for a new profile.
    auto *settle = new QTimer(this);
    settle->setSingleShot(true);
    settle->setInterval(50);
    const auto revision = [profileDir] {
        struct stat st{};
        const auto path = QFile::encodeName(profileDir + "/profile.json");
        ::stat(path.constData(), &st);
        return std::make_tuple(st.st_ino, st.st_ctim.tv_sec, st.st_ctim.tv_nsec);
    };
    connect(&m_profileWatcher, &QFileSystemWatcher::directoryChanged, settle,
            [this, settle, runtimeDir](const QString &path) {
                if (path == runtimeDir)
                    m_sessionChanged = true;
                settle->start();
            });
    connect(settle, &QTimer::timeout, this, [this, watchProfile, revision, previous = revision()]() mutable {
        watchProfile();
        const auto next = revision();
        if (next != previous || m_sessionChanged) {
            m_sessionChanged = false;
            previous = next;
            emit profileChanged();
        }
    });
    m_debounce.setSingleShot(true);
    m_debounce.setInterval(280);
    connect(&m_watcher, &QFileSystemWatcher::fileChanged, this, [this] { m_debounce.start(); });
    connect(&m_watcher, &QFileSystemWatcher::directoryChanged, this, [this] { m_debounce.start(); });
    connect(&m_debounce, &QTimer::timeout, this, &Theme::reload);
    const auto hyprctl = QStandardPaths::findExecutable("hyprctl");
    if (!hyprctl.isEmpty() && !qEnvironmentVariableIsEmpty("HYPRLAND_INSTANCE_SIGNATURE")) {
        const auto request = [this, hyprctl] {
            if (m_hyprctl.state() == QProcess::NotRunning)
                m_hyprctl.start(hyprctl, {"-j", "getoption", "decoration:rounding"}, QIODevice::ReadOnly);
        };
        const auto socket = qEnvironmentVariable("XDG_RUNTIME_DIR") + "/hypr/" +
                            qEnvironmentVariable("HYPRLAND_INSTANCE_SIGNATURE") + "/.socket2.sock";
        const auto listen = [this, socket] { m_events.connectToServer(socket, QIODevice::ReadOnly); };
        connect(&m_events, &QLocalSocket::readyRead, this, [this, request] {
            while (m_events.canReadLine())
                if (m_events.readLine().startsWith("configreloaded>>"))
                    request();
        });
        connect(&m_events, &QLocalSocket::disconnected, this, [this, listen] {
            QTimer::singleShot(1000, this, listen);
        });
        connect(&m_hyprctl, &QProcess::finished, this, [this](int code, QProcess::ExitStatus) {
            const auto result = QJsonDocument::fromJson(m_hyprctl.readAllStandardOutput()).object();
            m_hyprctl.readAllStandardError();
            const int radius = result.value("int").toInt(-1);
            if (code == 0 && radius >= 0 && radius != m_radius) {
                m_radius = radius;
                emit changed();
            }
        });
        listen();
        request();
    }
    reload();
}

void Theme::selectAppearance(const QString &style) {
    if (m_style == style) return;
    m_style = style;
    reload();
}

void Theme::reload() {
    const auto base = QDir::homePath() + "/.local/state/omarchy";
    const auto current = base + "/current";
    const auto file = current + "/theme/colors.toml";
    const QFileInfo wallpaper(current + "/background");
    watch(m_watcher, {base, current, current + "/theme", file, wallpaper.filePath()});
    const auto key = wallpaper.canonicalFilePath() + "|" + QString::number(wallpaper.size()) + "|" +
                     QString::number(wallpaper.lastModified().toMSecsSinceEpoch()) + "|" +
                     QString::number(wallpaper.metadataChangeTime().toMSecsSinceEpoch());
    if (key != m_wallpaperKey) {
        m_wallpaperKey = key;
        emit wallpaperChanged();
        emit profileChanged();
    }
    const auto data = QString::fromUtf8(contents(file));
    auto color = [&data](const QString &key, const QString &fallback) {
        const QRegularExpression pattern("^\\s*" + key + "\\s*=\\s*[\"']?(#[0-9a-fA-F]{6})\\b",
                                         QRegularExpression::MultilineOption);
        const auto match = pattern.match(data);
        return match.hasMatch() ? match.captured(1) : fallback;
    };
    const bool desktop = m_style == "omarchy";
    const bool light = m_style == "light" ||
        (m_style == "system" && QGuiApplication::styleHints()->colorScheme() == Qt::ColorScheme::Light);
    const QString accent = desktop ? color("accent", "#FFD60A") : light ? "#4c45bb" : "#b6acff";
    const QString background = desktop ? color("background", "#161719") : light ? "#f8f9fc" : "#191a23";
    const QString foreground = desktop ? color("foreground", "#eeeeee") : light ? "#1c2030" : "#eceefa";
    if (accent != m_accent || background != m_background || foreground != m_foreground) {
        m_accent = accent;
        m_background = background;
        m_foreground = foreground;
        m_light = QColor(background).lightnessF() > 0.5;
        emit changed();
    }
}

Locale::Locale(QObject *parent) : QTranslator(parent) {
    connect(&m_picker, &QProcess::errorOccurred, this, [this](QProcess::ProcessError e) {
        if (e == QProcess::FailedToStart) emit pickerFailed();
    });
    connect(&m_picker, &QProcess::finished, this, [this](int code, QProcess::ExitStatus) {
        const auto color = QString::fromLatin1(m_picker.readAllStandardOutput().trimmed());
        m_picker.readAllStandardError();
        if (code == 0 && QRegularExpression("^#[0-9a-fA-F]{6}$").match(color).hasMatch())
            emit picked(color);
    });
    connect(&m_watcher, &QFileSystemWatcher::fileChanged, this, &Locale::reload);
    connect(&m_watcher, &QFileSystemWatcher::directoryChanged, this, &Locale::reload);
    reload();
}

void Locale::pick() {
    if (m_picker.state() == QProcess::NotRunning)
        m_picker.start("/usr/bin/hyprpicker", {"-b", "-q", "-f", "hex"});
}

QString Locale::translate(const char *, const char *source, const char *, int) const {
    return m_catalog.value(QString::fromUtf8(source)).toString();
}

QString Locale::number(int value) const {
    return QLocale(m_language).toString(value);
}

void Locale::select(const QString &preference) {
    if (m_preference == preference)
        return;
    m_preference = preference;
    reload();
}

void Locale::copy(const QString &text) {
    QGuiApplication::clipboard()->setText(text);
}

void Locale::reload() {
    const auto config = QStandardPaths::writableLocation(QStandardPaths::ConfigLocation);
    const auto path = config + "/omarchy/language";
    watch(m_watcher, {config, config + "/omarchy", path});
    auto language = m_preference == "system" ? QString::fromUtf8(contents(path)).trimmed() : m_preference;
    static const QRegularExpression code(R"(\A[a-z]{2,3}(-[A-Z]{2})?\z)");
    if (!code.match(language).hasMatch())
        language = "en";
    if (language == m_language)
        return;
    m_language = language;
    const auto base = language.section('-', 0, 0);
    m_catalog = QJsonDocument::fromJson(contents(":/i18n/" + base + ".json")).object();
    if (base != language) {
        const auto regional = QJsonDocument::fromJson(contents(":/i18n/" + language + ".json")).object();
        for (auto it = regional.begin(); it != regional.end(); ++it)
            m_catalog.insert(it.key(), it.value());
    }
    const QLocale locale(language);
    QLocale::setDefault(locale);
    m_rtl = locale.textDirection() == Qt::RightToLeft;
    emit changed();
}

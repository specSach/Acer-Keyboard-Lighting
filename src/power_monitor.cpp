#include "gui.h"
#include "power_monitor.h"
#include <QCoreApplication>
#include <QDBusConnection>
#include <QDBusConnectionInterface>
#include <QDBusServiceWatcher>
#include <QProcess>
#include <QDateTime>
#include <QDir>
#include <QFileSystemWatcher>
#include <QSocketNotifier>
#include <QDBusInterface>
#include <QDBusUnixFileDescriptor>
#include <QDBusReply>
#include <QTimeZone>
#include <sys/timerfd.h>
#include <unistd.h>
#include <libudev.h>
#include "idle.h"
#include "output_power.h"
#include <QtQml/qqmlregistration.h>
#include "acer-kbd/src/controller.cxxqt.h"
#include <QThreadPool>
#include <map>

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

namespace {
struct Idle {
    wl_display *display = nullptr;
    wl_registry *registry = nullptr;
    wl_seat *seat = nullptr;
    ext_idle_notifier_v1 *notifier = nullptr;
    ext_idle_notification_v1 *dim = nullptr, *off = nullptr;
    std::function<void(int)> changed;
    struct Output {
        Idle *owner;
        wl_output *output;
        zwlr_output_power_v1 *power = nullptr;
        int mode = -1;
        Output(Idle *i, wl_output *o) : owner(i), output(o) {}
        ~Output() {
            if (power) zwlr_output_power_v1_destroy(power);
            wl_output_destroy(output);
        }
    };
    std::map<uint32_t, Output> outputs;
    zwlr_output_power_manager_v1 *manager = nullptr;
    std::function<void(bool)> blanked;
    bool follow = false;
    void report() {
        bool known = false;
        for (const auto &[id, out] : outputs) {
            if (out.mode == 1) { blanked(false); return; }
            known |= out.mode == 0;
        }
        if (known) blanked(true);
    }
    void subscribeOutputs() {
        if (!manager) return;
        static const zwlr_output_power_v1_listener listener = {
            [](void *ptr, zwlr_output_power_v1 *, uint32_t mode) {
                auto &out = *static_cast<Output *>(ptr);
                out.mode = int(mode);
                out.owner->report();
            },
            [](void *ptr, zwlr_output_power_v1 *) {
                auto &out = *static_cast<Output *>(ptr);
                out.mode = -1;
                out.owner->report();
            }};
        for (auto &[id, out] : outputs) {
            if (out.power) continue;
            out.power = zwlr_output_power_manager_v1_get_output_power(manager, out.output);
            zwlr_output_power_v1_add_listener(out.power, &listener, &out);
        }
    }
    bool listen(int first, int second, bool track) {
        follow = track;
        display = wl_display_connect(nullptr);
        if (!display)
            return false;
        registry = wl_display_get_registry(display);
        static const wl_registry_listener globals = {
            [](void *ptr, wl_registry *r, uint32_t name, const char *type, uint32_t version) {
                auto &self = *static_cast<Idle *>(ptr);
                if (self.follow && !strcmp(type, "wl_output")) {
                    auto *out = static_cast<wl_output *>(wl_registry_bind(r, name, &wl_output_interface, 1));
                    self.outputs.try_emplace(name, &self, out);
                    self.subscribeOutputs();
                }
                if (self.follow && !strcmp(type, "zwlr_output_power_manager_v1")) {
                    self.manager = static_cast<zwlr_output_power_manager_v1 *>(
                        wl_registry_bind(r, name, &zwlr_output_power_manager_v1_interface, 1));
                    self.subscribeOutputs();
                }
                if (!strcmp(type, "wl_seat") && !self.seat)
                    self.seat = static_cast<wl_seat *>(wl_registry_bind(r, name, &wl_seat_interface, 1));
                if (!strcmp(type, "ext_idle_notifier_v1") && !self.notifier)
                    self.notifier = static_cast<ext_idle_notifier_v1 *>(
                        wl_registry_bind(r, name, &ext_idle_notifier_v1_interface, qMin(version, 2u)));
            },
            [](void *ptr, wl_registry *, uint32_t name) {
                auto &self = *static_cast<Idle *>(ptr);
                if (self.outputs.erase(name)) self.report();
            }};
        wl_registry_add_listener(registry, &globals, this);
        if (wl_display_roundtrip(display) < 0 || (track && wl_display_roundtrip(display) < 0))
            return false;
        if (!first) return true;
        if (!seat || !notifier)
            return false;
        static const ext_idle_notification_v1_listener listener = {
            [](void *ptr, ext_idle_notification_v1 *source) {
                auto &self = *static_cast<Idle *>(ptr);
                self.changed(source == self.dim ? 1 : 2);
            },
            [](void *ptr, ext_idle_notification_v1 *) { static_cast<Idle *>(ptr)->changed(0); }};
        // A movie can inhibit display sleep, but the keyboard can still dim.
        auto subscribe = ext_idle_notifier_v1_get_version(notifier) >= 2
            ? ext_idle_notifier_v1_get_input_idle_notification : ext_idle_notifier_v1_get_idle_notification;
        dim = subscribe(notifier, first * 1000, seat);
        ext_idle_notification_v1_add_listener(dim, &listener, this);
        if (second) {
            off = subscribe(notifier, second * 1000, seat);
            ext_idle_notification_v1_add_listener(off, &listener, this);
        }
        return wl_display_flush(display) >= 0;
    }
    ~Idle() {
        outputs.clear();
        if (manager) zwlr_output_power_manager_v1_destroy(manager);
        if (dim)
            ext_idle_notification_v1_destroy(dim);
        if (off)
            ext_idle_notification_v1_destroy(off);
        if (notifier)
            ext_idle_notifier_v1_destroy(notifier);
        if (seat)
            wl_seat_destroy(seat);
        if (registry)
            wl_registry_destroy(registry);
        if (display)
            wl_display_disconnect(display);
    }
};
} // namespace

int run_power_monitor(int dim, int off, int lockMode, bool sleep, bool clock, bool panel, bool shutdown, bool power) {
    int argc = 1;
    char name[] = "acer-kbd";
    char *argv[] = {name, nullptr};
    QCoreApplication app(argc, argv);
    PowerEvents events(power);
    // Destroy the pool (joining its worker) before the signal receiver.
    QThreadPool worker;
    worker.setMaxThreadCount(1);
    worker.setExpiryTimeout(-1);
    bool running = false;
    bool pending = false, locked = false, sleeping = false;
    int level = 0, retries = 0;
    bool resume = false, recovering = false;
    bool lock = lockMode != 0;
    const bool track = lockMode >= 2;
    bool blanked = false;
    QDBusUnixFileDescriptor inhibitor;
    std::unique_ptr<QDBusInterface> manager;
    if (sleep || lock || shutdown)
        manager = std::make_unique<QDBusInterface>("org.freedesktop.login1", "/org/freedesktop/login1",
                             "org.freedesktop.login1.Manager", QDBusConnection::systemBus());
    auto inhibit = [&] {
        if (!sleep && !shutdown)
            return;
        const QString what = sleep && shutdown ? "sleep:shutdown" : sleep ? "sleep" : "shutdown";
        QDBusReply<QDBusUnixFileDescriptor> fd =
            manager->call("Inhibit", what, "Keyboard Lighting", "Switch off the keyboard", "delay");
        if (fd.isValid())
            inhibitor = fd.value();
    };
    inhibit();
    QTimer retry;
    retry.setSingleShot(true);
    auto sync = [&] {
        retry.stop();
        // Keep only one pending update if more signals arrive during a fade.
        pending = running;
        if (pending) {
            interrupt_update();
            return;
        }
        running = true;
        recovering = resume;
        resume = false;
        worker.start([&events, level, locked = locked || blanked, sleeping, recovering] {
            emit events.updateFinished(session_update(level, locked, sleeping, recovering));
        });
    };
    QObject::connect(&retry, &QTimer::timeout, &app, sync);
    QTimer settle;
    settle.setSingleShot(true);
    QObject::connect(&settle, &QTimer::timeout, &app, sync);
    if (shutdown) {
        QDBusConnection::systemBus().connect("org.freedesktop.login1", "/org/freedesktop/login1",
            "org.freedesktop.login1.Manager", "PrepareForShutdown", &events, SLOT(shutdownRequested(bool)));
        QObject::connect(&events,&PowerEvents::shuttingDown,&app,[&](bool active){
            sleeping=active;
            if (!active) inhibit();
            settle.stop();
            sync();
        });
    }
    // sysfs backlight events arrive via udev, not QFileSystemWatcher.
    std::unique_ptr<udev,decltype(&udev_unref)> devices(panel ? udev_new() : nullptr, udev_unref);
    std::unique_ptr<udev_monitor,decltype(&udev_monitor_unref)> brightness(
        devices ? udev_monitor_new_from_netlink(devices.get(),"udev") : nullptr, udev_monitor_unref);
    if (panel) {
        if (!brightness || udev_monitor_filter_add_match_subsystem_devtype(brightness.get(),"backlight",nullptr)<0
            || udev_monitor_enable_receiving(brightness.get())<0)
            qWarning("Backlight events unavailable");
        else {
            auto *fd=new QSocketNotifier(udev_monitor_get_fd(brightness.get()),QSocketNotifier::Read,&app);
            QObject::connect(fd,&QSocketNotifier::activated,&app,[&]{
                if (auto *device=udev_monitor_receive_device(brightness.get())) {
                    if (!sleeping && !resume && !(recovering && running)) settle.start(160);
                    udev_device_unref(device);
                }
            });
        }
    }
    if (power)
        QObject::connect(&events, &PowerEvents::changed, &app, [&] {
            if (!sleeping && !resume && !settle.isActive() && !(recovering && running))
                sync();
        });
    Idle idle;
    idle.changed = [&](int next) {
        if (level != next) {
            level = next;
            settle.start(40);
        }
    };
    idle.blanked = [&](bool dark) {
        if (blanked == dark) return;
        blanked = dark;
        if (!dark) level = 0;
        settle.start(40);
    };
    if (dim || track) {
        if (!idle.listen(dim, off, track)) {
            qWarning("Wayland idle notification unavailable");
            return 1;
        }
        auto *fd = new QSocketNotifier(wl_display_get_fd(idle.display), QSocketNotifier::Read, &app);
        QObject::connect(fd, &QSocketNotifier::activated, &app, [&] {
            if (wl_display_dispatch(idle.display) < 0 || wl_display_flush(idle.display) < 0)
                app.exit(1);
        });
    }
    // Omarchy's native locker does not always publish logind LockedHint.
    // Treat its transition log as a wake-up only; query the actual lock via IPC.
    QFileSystemWatcher shell;
    QHash<QString, qint64> offsets;
    const auto instances = qEnvironmentVariable("XDG_RUNTIME_DIR") + "/quickshell/by-id";
    auto watchShell = [&] {
        if (!shell.directories().contains(instances))
            shell.addPath(instances);
        for (auto &id : QDir(instances).entryList(QDir::Dirs | QDir::NoDotAndDotDot)) {
            const auto path = instances + "/" + id + "/log.log";
            if (!shell.files().contains(path) && shell.addPath(path))
                offsets[path] = QFileInfo(path).size();
        }
    };
    auto checkLock = [&] {
        QProcess query;
        query.start("/usr/share/omarchy/bin/omarchy-shell", {"lock", "isLocked"});
        if (query.waitForFinished(800) && query.exitCode() == 0) {
            auto result = query.readAllStandardOutput().trimmed();
            if (result == "true" || result == "false")
                emit events.lockChanged(result == "true");
        } else
            query.kill();
    };
    // With DPMS, the display itself is authoritative, even on the lock screen.
    lock = lock && !(lockMode == 2 && idle.manager);
    settle.stop();
    if (lock) {
        QObject::connect(&events, &PowerEvents::lockChanged, &app, [&](bool next) {
            if (locked != next) {
                locked = next;
                settle.start(40);
            }
        });
        const auto session = qEnvironmentVariable("XDG_SESSION_ID");
        if (!session.isEmpty()) {
            QDBusReply<QDBusObjectPath> path = manager->call("GetSession", session);
            if (path.isValid()) {
                QDBusConnection::systemBus().connect(
                    "org.freedesktop.login1", path.value().path(), "org.freedesktop.DBus.Properties",
                    "PropertiesChanged", &events, SLOT(sessionProperties(QString, QVariantMap, QStringList)));
                QDBusInterface user("org.freedesktop.login1", path.value().path(),
                                    "org.freedesktop.login1.Session", QDBusConnection::systemBus());
                locked = user.property("LockedHint").toBool();
            }
        }
        watchShell();
        QObject::connect(&shell, &QFileSystemWatcher::directoryChanged, &app, [&] {
            watchShell();
            checkLock();
        });
        QObject::connect(&shell, &QFileSystemWatcher::fileChanged, &app, [&](const QString &path) {
            QFile file(path);
            if (!file.open(QIODevice::ReadOnly)) {
                offsets.remove(path);
                return;
            }
            auto &offset = offsets[path];
            file.seek(qMax<qint64>(0, qMax<qint64>(file.size() - 16384, offset > file.size() ? 0 : offset - 128)));
            const auto data = file.read(16384);
            offset = file.pos();
            if (data.contains("omarchy lock ") &&
                (data.contains("session-locked=") || data.contains("unlocked")))
                checkLock();
        });
        checkLock();
        settle.stop();
    }
    // One absolute wake-up per boundary, also invalidated by clock changes.
    const int clockFd = clock ? timerfd_create(CLOCK_REALTIME, TFD_CLOEXEC | TFD_NONBLOCK) : -1;
    auto schedule = [&] {
        if (clockFd < 0)
            return;
        const auto next = QDateTime::currentDateTime().addSecs(next_boundary());
        itimerspec timer{};
        timer.it_value.tv_sec = next.toSecsSinceEpoch();
        timerfd_settime(clockFd, TFD_TIMER_ABSTIME | TFD_TIMER_CANCEL_ON_SET, &timer, nullptr);
    };
    QFileSystemWatcher timezone;
    if (clock) {
        if (clockFd < 0)
            return 1;
        schedule();
        auto *fd = new QSocketNotifier(clockFd, QSocketNotifier::Read, &app);
        QObject::connect(fd, &QSocketNotifier::activated, &app, [&] {
            uint64_t ticks;
            const auto result = read(clockFd, &ticks, sizeof ticks);
            Q_UNUSED(result);
            schedule();
            sync();
        });
        timezone.addPath("/etc/localtime");
        QObject::connect(&timezone, &QFileSystemWatcher::fileChanged, &app, [&] {
            timezone.addPath("/etc/localtime");
            schedule();
            sync();
        });
    }
    QObject::connect(&events, &PowerEvents::preparing, &app, [&](bool goingDown) {
        if (sleep)
            sleeping = goingDown;
        retries = 0;
        resume = false;
        if (goingDown) {
            if (sleep) {
                settle.stop();
                sync();
            }
        } else {
            level = 0;
            resume = sleep;
            inhibit();
            schedule();
            if (lock)
                checkLock();
            // Resume must work even when UPower is unavailable.
            settle.start(500);
        }
    });
    QObject::connect(&events, &PowerEvents::updateFinished, &app, [&](bool ok) {
        running = false;
        if (sleeping && !pending)
            inhibitor = QDBusUnixFileDescriptor();
        const bool failed = !ok;
        if (failed && recovering && !sleeping) resume = true;
        if (pending) {
            sync();
        } else if (failed && !sleeping && retries < 4) {
            retry.start(250 << retries++);
        } else {
            if (failed) qWarning("Keyboard update failed after %d attempts", retries + 1);
            retries = 0;
        }
    }, Qt::QueuedConnection);
    QTimer::singleShot(0, &app, sync);
    const int result = app.exec();
    if (clockFd >= 0)
        close(clockFd);
    return result;
}

// Adapted from Omacut's PortalFilePicker (MIT; see LICENSE).
#include "portal.h"
#include <QDBusConnection>
#include <QDBusMessage>
#include <QDBusPendingReply>
#include <QRandomGenerator>
#include <QUrl>

namespace {
const QString service = "org.freedesktop.portal.Desktop";
const QString request = "org.freedesktop.portal.Request";
}

Portal::~Portal() { clear(true); }

void Portal::clear(bool cancel) {
    if (pending) {
        pending->deleteLater();
        pending = nullptr;
    }
    if (path.isEmpty())
        return;
    auto bus = QDBusConnection::sessionBus();
    bus.disconnect(service, path, request, "Response", this, SLOT(response(uint,QVariantMap)));
    if (cancel)
        bus.send(QDBusMessage::createMethodCall(service, path, request, "Close"));
    path.clear();
}

bool Portal::subscribe(const QString &next) {
    path = next;
    if (QDBusConnection::sessionBus().connect(service, path, request, "Response", this,
                                             SLOT(response(uint,QVariantMap))))
        return true;
    clear(true);
    emit failed();
    return false;
}

void Portal::choose(bool save, const QString &title) {
    clear(true);
    saving = save;
    auto bus = QDBusConnection::sessionBus();
    const auto token = "kbd_" + QString::number(QRandomGenerator::global()->generate());
    const auto sender = bus.baseService().mid(1).replace('.', '_');
    // A fast portal can signal the result before the method reply arrives.
    if (!subscribe("/org/freedesktop/portal/desktop/request/" + sender + "/" + token))
        return;
    QVariantMap options{{"handle_token", token}, {"modal", true}};
    if (save)
        options.insert("current_name", "acer-kbd.json");
    auto call = QDBusMessage::createMethodCall(service, "/org/freedesktop/portal/desktop",
        "org.freedesktop.portal.FileChooser", save ? "SaveFile" : "OpenFile");
    call << QString() << title << options;
    auto *watcher = new QDBusPendingCallWatcher(bus.asyncCall(call, 10000), this);
    pending = watcher;
    connect(watcher, &QDBusPendingCallWatcher::finished, this, [this, watcher] {
        if (watcher != pending)
            return;
        QDBusPendingReply<QDBusObjectPath> reply = *watcher;
        watcher->deleteLater();
        pending = nullptr;
        if (reply.isError()) {
            clear(true);
            emit failed();
        } else if (reply.value().path() != path) {
            clear(false);
            subscribe(reply.value().path());
        }
    });
}

void Portal::response(uint code, const QVariantMap &data) {
    clear(false);
    if (code == 1)
        return;
    const QUrl url(data.value("uris").toStringList().value(0));
    if (code != 0 || !url.isLocalFile() || !url.host().isEmpty()) {
        emit failed();
        return;
    }
    emit selected(saving, url.toLocalFile());
}

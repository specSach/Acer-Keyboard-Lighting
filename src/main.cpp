#include "gui.h"
#include "theme.h"
#include "power_monitor.h"
#include "portal.h"
#include "studio.h"

#include <QGuiApplication>
#include <QIcon>
#include <QQmlApplicationEngine>
#include <QQmlContext>
#include <QQuickStyle>
#include <QQuickWindow>

// Rust owns the controller and CLI. This adapter only sets up the Qt shell.
static int showWindow(int (*test)(QQuickWindow *), bool quick) {
    int argc = 1;
    char applicationName[] = "acer-kbd";
    char *argv[] = {applicationName, nullptr};
    QGuiApplication app(argc, argv);
    app.setOrganizationName("AcerKbd");
    app.setApplicationName("acer-kbd");
    app.setApplicationVersion("1.0.0-rc.1");
    app.setDesktopFileName("acer-kbd");
    app.setWindowIcon(QIcon(":/acer-kbd.svg"));
    QQuickStyle::setStyle("Material");

    Locale locale;
    app.installTranslator(&locale);
    Theme theme;
    PowerEvents supply;
    QObject::connect(&supply, &PowerEvents::preparing, &supply, [&supply](bool sleeping) {
        if (!sleeping)
            QTimer::singleShot(800, &supply, &PowerEvents::changed);
    });
    Portal portal;
    QQmlApplicationEngine engine;
    engine.rootContext()->setContextProperty("quickLaunch", quick);
    auto *studio = new PaletteStudio;
    engine.addImageProvider("studio", studio);
    engine.rootContext()->setContextProperty("paletteStudio", studio);
    QObject::connect(&locale, &Locale::changed, &engine, &QQmlEngine::retranslate);
    engine.rootContext()->setContextProperty("appLocale", &locale);
    engine.rootContext()->setContextProperty("appTheme", &theme);
    engine.rootContext()->setContextProperty("supplyEvents", &supply);
    engine.rootContext()->setContextProperty("filePicker", &portal);
    engine.load(QUrl("qrc:/Main.qml"));
    if (engine.rootObjects().isEmpty())
        return 1;
    auto *window = qobject_cast<QQuickWindow *>(engine.rootObjects().constFirst());
    if (!window)
        return 1;
    if (test)
        return test(window);
    // Omarchy's offscreen app inspection protocol.
    const auto shot = qEnvironmentVariable("OMARCHY_LOOK_SCREENSHOT");
    if (!shot.isEmpty()) {
        const auto image = qEnvironmentVariable("OMARCHY_LOOK_STUDIO_IMAGE");
        if (!image.isEmpty())
            studio->load(image);
        const auto size = qEnvironmentVariable("OMARCHY_LOOK_SIZE").split('x');
        if (size.size() == 2)
            window->resize(size[0].toInt(), size[1].toInt());
        const auto keys = qEnvironmentVariable("OMARCHY_LOOK_KEYS").split(' ', Qt::SkipEmptyParts);
        int delay = 800;
        for (const auto &key : keys) {
            QTimer::singleShot(delay, window, [window, key] {
                for (auto *shortcut : window->findChildren<QObject *>()) {
                    if (shortcut->inherits("QQuickShortcut") && shortcut->property("enabled").toBool()
                        && QKeySequence(shortcut->property("sequence").toString()) == QKeySequence(key)) {
                        QMetaObject::invokeMethod(shortcut, "activated");
                        break;
                    }
                }
            });
            delay += 400;
        }
        QTimer::singleShot(delay + qEnvironmentVariableIntValue("OMARCHY_LOOK_DELAY_MS"),
                           window, [window, shot] {
            QCoreApplication::exit(window->grabWindow().save(shot) ? 0 : 1);
        });
    }
    return app.exec();
}

int run_window(int (*test)(QQuickWindow *)) { return showWindow(test, false); }
int run_gui(bool quick) { return showWindow(nullptr, quick); }

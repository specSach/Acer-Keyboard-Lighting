// cxx-qt links QtGui but does not set the flag used by QtTest's GUI helpers.
#ifndef QT_GUI_LIB
#define QT_GUI_LIB
#endif
#include <QFile>
#include <QQuickItem>
#include <QQuickWindow>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTest>
#include <QTimer>
#include <ctime>

int run_window(int (*test)(QQuickWindow *));

namespace {
QQuickItem *findItem(QQuickItem *root, const QString &name) {
    if (root->objectName() == name)
        return root;
    for (auto *child : root->childItems())
        if (auto *found = findItem(child, name))
            return found;
    return nullptr;
}

#define CHECK(expr) do { if (!(expr)) { qCritical() << #expr << "failed at line" << __LINE__; return 1; } } while (false)

int exercise(QQuickWindow *window) {
    auto *backend = window->property("backend").value<QObject *>();
    CHECK(backend);
    auto item = [window](const char *name) { return findItem(window->contentItem(), name); };
    auto click = [&](const char *name) {
        auto *control = item(name);
        if (!control || !control->isVisible() || !control->isEnabled())
            return false;
        QTest::mouseClick(window, Qt::LeftButton, Qt::NoModifier,
                          control->mapToScene(control->boundingRect().center()).toPoint());
        QTest::qWait(50);
        return true;
    };
    auto section = [window](int index) {
        QTest::keyClick(window, static_cast<Qt::Key>(Qt::Key_1 + index), Qt::AltModifier);
        QTest::qWait(60);
        return window->property("section").toInt() == index;
    };
    window->resize(852, 688);
    CHECK(QTest::qWaitForWindowExposed(window));
    CHECK(QTest::qWaitFor([&] { return backend->property("available").toBool(); }));
    const auto theme = backend->property("details");
    CHECK(section(4));
    CHECK(click("language-ru"));
    CHECK(window->title() == QStringLiteral("Подсветка клавиатуры"));
    CHECK(click("language-en"));
    CHECK(window->title() == "Keyboard lighting");
    CHECK(click("language-system"));
    CHECK(section(0));
    CHECK(click("quickToggle"));
    CHECK(window->property("quick").toBool());
    CHECK(click("quickToggle"));
    CHECK(!window->property("quick").toBool());
    CHECK(!click("customColor"));
    QTest::keyClick(window, Qt::Key_C);
    CHECK(!window->property("dialogOpen").toBool());
    CHECK(click("mode-manual"));
    CHECK(QTest::qWaitFor([&] { return window->property("canEdit").toBool(); }));
    const auto original = backend->property("details");
    CHECK(click("customColor"));
    QTest::qWait(250);
    CHECK(click("hexField"));
    QTest::keyClick(window, Qt::Key_A, Qt::ControlModifier);
    for (const char digit : QByteArray("ABC123"))
        QTest::keyClick(window, static_cast<Qt::Key>(digit));
    CHECK(click("favoriteColor"));
    CHECK(backend->property("preferences").toString().contains("#abc123"));
    CHECK(backend->property("details") == original);
    QTest::keyClick(window, Qt::Key_Escape);
    QTest::qWait(250);
    CHECK(!window->property("dialogOpen").toBool());
    CHECK(click("mode-theme"));
    CHECK(QTest::qWaitFor([&] { return backend->property("details") == theme; }));
    CHECK(section(2));
    CHECK(click("screenPreview"));
    CHECK(!backend->property("busy").toBool());
    CHECK(backend->property("details") == theme);
    QSignalSpy busy(backend, SIGNAL(busyChanged()));
    CHECK(busy.isValid());
    QTest::keyClick(window, Qt::Key_1);
    QTest::keyClick(window, Qt::Key_3);
    QTest::keyClick(window, Qt::Key_2);
    QTest::qWait(220);
    CHECK(busy.isEmpty());
    QTest::keyClick(window, Qt::Key_1);
    QTest::keyClick(window, Qt::Key_2);
    QTest::keyClick(window, Qt::Key_3);
    CHECK(QTest::qWaitFor([&] { return busy.size() == 2; }));
    CHECK(backend->property("mode") == "wallpaper");
    CHECK(section(0));
    CHECK(!click("customColor"));
    QTest::keyClick(window, Qt::Key_C);
    CHECK(!window->property("dialogOpen").toBool());
    CHECK(QMetaObject::invokeMethod(backend,"chooseColor",Q_ARG(QString,QString("#abcdef"))));
    CHECK(backend->property("mode") == "wallpaper" && !backend->property("busy").toBool());
    CHECK(section(7));
    auto *studio = window->property("studio").value<QObject *>();
    CHECK(studio);
    auto load = [&](const QString &file) {
        return QMetaObject::invokeMethod(studio, "load", Q_ARG(QString, file)) &&
               QTest::qWaitFor([&] { return !studio->property("loading").toBool(); });
    };
    const auto wallpaper = backend->property("details");
    const auto samples = backend->property("samples");
    busy.clear();
    QImage photo(600, 300, QImage::Format_ARGB32);
    photo.fill(QColor("#2458cf"));
    for (int y = 0; y < photo.height(); ++y)
        for (int x = 0; x < 200; ++x)
            photo.setPixelColor(x, y, QColor("#ff7700"));
    for (const auto *extension : {"jpg", "webp", "png"}) {
        const auto file = qEnvironmentVariable("HOME") + "/test image." + extension;
        CHECK(photo.save(file));
        CHECK(load(file));
        CHECK(studio->property("colors").toStringList().size() >= 2);
        CHECK(QFile::remove(file));
    }
    CHECK(window->property("studioColor") == "#2458cf");
    CHECK(click("studioSwatch1"));
    CHECK(window->property("studioColor") == "#ff7700");
    CHECK(click("studioFavorite"));
    CHECK(backend->property("preferences").toString().contains("#ff7700"));
    CHECK(!click("studioApply"));
    CHECK(backend->property("details") == wallpaper && backend->property("samples") == samples);
    CHECK(busy.isEmpty());
    QTest::keyClick(window, Qt::Key_1);
    CHECK(QTest::qWaitFor([&] { return window->property("canEdit").toBool(); }));
    CHECK(click("studioApply"));
    CHECK(QTest::qWaitFor([&] { return !backend->property("busy").toBool(); }));
    CHECK(backend->property("preferences").toString().count("#ff7700") == 2);
    CHECK(click("clearStudio"));
    CHECK(studio->property("source").toString().isEmpty());
    CHECK(window->property("studioColor").toString().isEmpty());
    CHECK(load(qEnvironmentVariable("HOME") + "/test image.png"));
    CHECK(studio->property("error") == "read");
    CHECK(!click("studioApply"));
    QFile invalid(qEnvironmentVariable("HOME") + "/invalid.png");
    CHECK(invalid.open(QIODevice::WriteOnly));
    CHECK(invalid.write("invalid") == 7);
    invalid.close();
    CHECK(load(invalid.fileName()));
    CHECK(studio->property("error") == "read");
    CHECK(invalid.resize(32 * 1024 * 1024 + 1));
    CHECK(load(invalid.fileName()));
    CHECK(studio->property("error") == "size");
    photo.fill(Qt::transparent);
    CHECK(photo.save(invalid.fileName()));
    CHECK(load(invalid.fileName()));
    CHECK(studio->property("error") == "empty");
    CHECK(studio->property("colors").toStringList().isEmpty());
    CHECK(section(8));
    const auto staticProfile = backend->property("details");
    busy.clear();
    CHECK(click("pattern-aurora"));
    CHECK(click("pattern-sakura"));
    CHECK(click("previewEffect"));
    QTest::qWait(220);
    CHECK(click("pattern-gradient"));
    CHECK(click("pattern-rainbow"));
    CHECK(click("pattern-breathing"));
    CHECK(backend->property("details") == staticProfile && busy.isEmpty());
    CHECK(section(4));
    CHECK(click("resetAll"));
    CHECK(window->property("dialogOpen").toBool());
    QTest::keyClick(window, Qt::Key_Escape);
    QTest::qWait(250);
    CHECK(backend->property("preferences").toString().contains("#abc123"));
    window->resize(395, 470);
    for (int i = 0; i < 9; ++i)
        CHECK(section(i));
    CHECK(window->property("compact").toBool());
    if (qEnvironmentVariableIsSet("ACER_KBD_STRESS")) {
        const bool extended = qEnvironmentVariable("ACER_KBD_STRESS") == "full";
        auto stats=[](const char *name,int step){
            QFile memory("/proc/self/smaps_rollup");
            if (!memory.open(QIODevice::ReadOnly)) return;
            for (const auto &line:memory.readAll().split('\n'))
                if (line.startsWith("Pss:"))
                    fprintf(stderr,"%s %d: %s process CPU %.3f s\n",name,step,line.constData(),
                            double(std::clock())/CLOCKS_PER_SEC);
        };
        window->resize(852,688);
        stats("navigation",0);
        for (int i=0;i<(extended ? 500 : 100);++i) {
            CHECK(section(i%9));
            if ((i+1)%25==0) stats("navigation",i+1);
        }
        CHECK(section(0));
        stats("modes",0);
        for (int i=0;i<(extended ? 100 : 20);++i) {
            const auto key=static_cast<Qt::Key>(Qt::Key_1+i%3);
            QTest::keyClick(window,key);
            QTest::qWait(180);
            CHECK(!backend->property("busy").toBool());
        }
        stats("modes", extended ? 100 : 20);
        CHECK(click("mode-manual"));
        CHECK(QTest::qWaitFor([&] { return window->property("canEdit").toBool(); }));
        stats("editor",0);
        for (int i=0;i<(extended ? 100 : 50);++i) {
            CHECK(click("customColor"));
            CHECK(window->property("dialogOpen").toBool());
            QTest::keyClick(window,Qt::Key_Escape);
            CHECK(QTest::qWaitFor([&]{return !window->property("dialogOpen").toBool();}));
            if ((i+1)%10==0) stats("editor",i+1);
        }
        window->hide();
        QTest::qWait(3500); // include expiry of transient UI caches
        stats("hidden",0);
        QEventLoop idle;
        QTimer::singleShot(extended ? 300000 : 60000, Qt::PreciseTimer, &idle, &QEventLoop::quit);
        idle.exec();
        stats("hidden",extended ? 300 : 60);
    }
    return 0;
}
}

extern "C" int run_ui_tests() {
    QTemporaryDir home;
    CHECK(home.isValid());
    qputenv("HOME", home.path().toUtf8());
    qputenv("XDG_CONFIG_HOME", home.path().toUtf8());
    // A real idle or display event must not invalidate our simulated profile.
    qputenv("XDG_RUNTIME_DIR", home.path().toUtf8());
    qputenv("XDG_CACHE_HOME", home.path().toUtf8());
    qputenv("QT_QPA_PLATFORM", "offscreen");
    qputenv("QT_QUICK_BACKEND", "software");
    qputenv("QT_QPA_PLATFORMTHEME", "");
    qputenv("OMARCHY_LOOK_SCREENSHOT", "test");
    qunsetenv("HYPRLAND_INSTANCE_SIGNATURE");
    static int warnings = 0;
    const auto old = qInstallMessageHandler([](QtMsgType type, const QMessageLogContext &, const QString &message) {
        if (type >= QtWarningMsg && type != QtInfoMsg) {
            fprintf(stderr, "%s\n", qPrintable(message));
            if (message.contains("qrc:/") || message.contains("QML") || message.contains("QFont::setPixelSize"))
                ++warnings;
        }
    });
    const int result = run_window(exercise);
    qInstallMessageHandler(old);
    CHECK(!QFile::exists(home.filePath("acer-kbd/profile.json")));
    CHECK(!QFile::exists(home.filePath("acer-kbd/interface.json")));
    return result || warnings;
}

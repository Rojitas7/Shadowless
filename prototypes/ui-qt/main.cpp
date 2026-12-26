#include <cstdio>
#include <QElapsedTimer>
#include <QFile>
#include <QGuiApplication>
#include <QQmlApplicationEngine>
#include <QQmlContext>
#include <QQuickWindow>
#include <QRegularExpression>
#include <QSGRendererInterface>
#include <QTextStream>
#include <QTimer>
#include <sys/times.h>
#include <unistd.h>
#include <clocale>

static QString procField(const char *file, const QString &key) {
    QFile f(file); if (!f.open(QIODevice::ReadOnly)) return {};
    for (const auto &l : QString::fromUtf8(f.readAll()).split('\n')) if (l.startsWith(key)) return l.section(QRegularExpression("\\s+"), 1, 1);
    return {};
}
// One JSON line with the numbers every prototype prints at exit (same fields in the Slint build).
static void benchReport(qint64 firstFrameMs, qint64 wallMs) {
    struct tms t; times(&t); const long hz = sysconf(_SC_CLK_TCK);
    QTextStream(stdout) << "BENCH {\"first_frame_ms\":" << firstFrameMs << ",\"wall_ms\":" << wallMs
        << ",\"cpu_ms\":" << (t.tms_utime + t.tms_stime) * 1000 / hz << ",\"rss_kb\":" << procField("/proc/self/status", "VmRSS:")
        << ",\"hwm_kb\":" << procField("/proc/self/status", "VmHWM:") << ",\"pss_kb\":" << procField("/proc/self/smaps_rollup", "Pss:") << "}\n" << Qt::flush;
}

int main(int argc, char **argv) {
    QElapsedTimer clock; clock.start();
    QQuickWindow::setGraphicsApi(QSGRendererInterface::OpenGL);   // mpv render API path
    QGuiApplication app(argc, argv);
    setlocale(LC_NUMERIC, "C");   // libmpv refuses to start with any other numeric locale
    const QString dir = argc > 1 ? argv[1] : ".";
    const int bench = (argc > 3 && QString(argv[2]) == "--bench") ? QString(argv[3]).toInt() : 0;
    QVariantList clips;
    QFile lib(dir + "/library.tsv");
    if (lib.open(QIODevice::ReadOnly)) for (const auto &l : QString::fromUtf8(lib.readAll()).split('\n', Qt::SkipEmptyParts)) {
        const auto c = l.split('\t'); if (c.size() < 4) continue;
        clips.append(QVariantMap{{"name", c[0]}, {"game", c[1]}, {"len", c[2]}, {"thumb", "file://" + c[3]}});
    }
    QQmlApplicationEngine engine;
    engine.rootContext()->setContextProperty("clips", clips);
    engine.rootContext()->setContextProperty("fixtureDir", dir);
    engine.rootContext()->setContextProperty("benchSeconds", bench);
    engine.rootContext()->setContextProperty("cycles", qEnvironmentVariableIntValue("SHADOWLESS_CYCLES"));
    engine.rootContext()->setContextProperty("noOverlay", qEnvironmentVariableIsSet("SHADOWLESS_NO_OVERLAY"));
    QObject::connect(&engine, &QQmlApplicationEngine::warnings, [](const QList<QQmlError> &w) { for (auto &e : w) fprintf(stderr, "QML: %s\n", qPrintable(e.toString())); });
    engine.loadFromModule("Shadowless", "Main");
    if (engine.rootObjects().isEmpty()) return 1;
    auto *win = qobject_cast<QQuickWindow *>(engine.rootObjects().first());
    qint64 first = -1;
    if (win) QObject::connect(win, &QQuickWindow::frameSwapped, [&] { if (first < 0) { first = clock.elapsed(); } });
    QObject::connect(&app, &QGuiApplication::aboutToQuit, [&] { if (bench) benchReport(first, clock.elapsed()); });
    if (bench) QTimer::singleShot(6000, [&] {   // player page is open from ~2 s to 7 s in the scripted scenario
        if (auto *p = engine.rootObjects().first()->findChild<QObject *>("player")) {
            auto g = [&](const char *k) { QVariant v; QMetaObject::invokeMethod(p, "getProperty", Q_RETURN_ARG(QVariant, v), Q_ARG(QString, QString::fromLatin1(k))); return v.toString(); };
            fprintf(stderr, "MPVSTATS hwdec=%s drop=%s dec_drop=%s vo_delayed=%s fps=%s\n", qPrintable(g("hwdec-current")), qPrintable(g("frame-drop-count")), qPrintable(g("decoder-frame-drop-count")), qPrintable(g("vo-delayed-frame-count")), qPrintable(g("estimated-vf-fps")));
        } });
    if (bench) QTimer::singleShot(bench * 1000, &app, &QGuiApplication::quit);
    return app.exec();
}

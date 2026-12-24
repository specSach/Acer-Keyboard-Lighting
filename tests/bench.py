"""Compare releases on this desktop without changing the saved profile or LEDs."""
import json
import os
from pathlib import Path
import statistics
import subprocess
import sys
import tempfile
import time

binary = str(Path(sys.argv[1]).resolve())
with tempfile.TemporaryDirectory() as work:
    env = dict(os.environ, XDG_CONFIG_HOME=work, XDG_CACHE_HOME=work,
               XDG_RUNTIME_DIR=work, QT_QPA_PLATFORM="offscreen", QT_QUICK_BACKEND="software")
    root = Path(work) / "acer-kbd"
    root.mkdir()
    (root / "profile.json").write_text(json.dumps(dict(mode="wallpaper", color="#89b4fa",
                                                      brightness=100, enabled=True)))
    for mode in ("algorithms", "theme"):
        timings = []
        for i in range(21):
            start = time.perf_counter()
            result = subprocess.check_output([binary, "preview", mode], env=env)
            timings.append((time.perf_counter() - start) * 1000)
        print(mode, "ms (first, warm median, warm max)", *(round(x, 2) for x in
              (timings[0], statistics.median(timings[1:]), max(timings[1:]))), json.loads(result).get("colors"))
    env.update(OMARCHY_LOOK_SCREENSHOT=work + "/idle.png", OMARCHY_LOOK_DELAY_MS="62500")
    with subprocess.Popen([binary], env=env) as app:
        proc = Path("/proc") / str(app.pid)
        hz = os.sysconf("SC_CLK_TCK")
        def ticks():
            return sum(map(int, (proc / "stat").read_text().split()[13:15]))
        time.sleep(2)
        cpu = []
        start = ticks()
        for i in range(60):
            time.sleep(1)
            end = ticks()
            cpu.append((end-start)*100/hz)
            start = end
        print("idle CPU% one core (mean, max)", statistics.mean(cpu), max(cpu))
        print([s for s in (proc/"smaps_rollup").read_text().splitlines() if s.startswith(("Pss:", "Rss:"))])
        assert app.wait(timeout=10) == 0

"""Compare v0.8.1 and the Qt-free oneshot using local Omarchy assets."""
import json
import os
from pathlib import Path
import statistics
import subprocess
import sys
import tempfile


def measure(command, images):
    with tempfile.TemporaryDirectory() as home:
        root = Path(home)
        env = dict(os.environ, HOME=home, XDG_CONFIG_HOME=home, XDG_CACHE_HOME=home,
                   XDG_RUNTIME_DIR=home)
        current = root / ".local/state/omarchy/current"
        current.mkdir(parents=True)
        profile = root / "acer-kbd/profile.json"
        profile.parent.mkdir()
        profile.write_text(json.dumps(dict(mode="wallpaper", color="#778899", enabled=False,
                                           brightness=35)))
        results = []
        for warm in [False, True]:
            cpu, rss = [], []
            for n, image in enumerate(images):
                (current / "theme.name").write_text(image.parent.parent.name)
                for name, file in [("background", image), ("theme", image.parent.parent)]:
                    link = current / name
                    link.unlink(missing_ok=True)
                    link.symlink_to(file)
                with subprocess.Popen(command, env=env) as proc:
                    _, status, usage = os.wait4(proc.pid, 0)
                    proc.returncode = os.waitstatus_to_exitcode(status)
                    assert not proc.returncode
                cpu.append(1000 * (usage.ru_utime + usage.ru_stime))
                rss.append(usage.ru_maxrss)
                saved = json.loads(profile.read_text())
                assert not saved["enabled"]
                if not warm:
                    results.append(saved["color"])
                else:
                    assert results[n] == saved["color"]
            print(command[0], "warm" if warm else "cold", "CPU ms total, median, max:",
                  *(round(v, 2) for v in (sum(cpu), statistics.median(cpu), max(cpu))),
                  "median peak RSS KiB", statistics.median(rss), flush=True)
        return results


images = sorted(Path("/usr/share/omarchy/themes").glob("*/backgrounds/[0-9]*.webp"))[:50]
assert images
assert measure([sys.argv[1], "sync-settled"], images) == measure([sys.argv[2]], images)
print("Matched", len(images), "sync results")

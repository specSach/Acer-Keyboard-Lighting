"""Compare all six colors and cold/warm costs using two binaries, no hardware."""
import json
import os
from pathlib import Path
import resource
import statistics
import subprocess
import sys
import tempfile


def cpu():
    usage = resource.getrusage(resource.RUSAGE_CHILDREN)
    return usage.ru_stime + usage.ru_utime


def compare(binary, files):
    with tempfile.TemporaryDirectory() as home:
        current = Path(home) / ".local/state/omarchy/current"
        current.mkdir(parents=True)
        link = current / "background"
        env = dict(os.environ, HOME=home, XDG_CONFIG_HOME=home, XDG_CACHE_HOME=home,
                   XDG_RUNTIME_DIR=home)
        results = []
        for iteration in range(2):
            elapsed = []
            for index, file in enumerate(files):
                link.unlink(missing_ok=True)
                link.symlink_to(file.resolve())
                start = cpu()
                row = json.loads(subprocess.check_output(
                    [binary, "preview", "algorithms"], env=env, timeout=6))
                elapsed.append((cpu() - start) * 1000)
                if not iteration:
                    results.append(row["colors"])
                else:
                    assert row["cached"] and row["colors"] == results[index], file
            print(binary, ("cold", "warm")[iteration], "CPU ms total, median, max:",
                  *(round(x, 2) for x in (sum(elapsed), statistics.median(elapsed), max(elapsed))))
        return results


images = sorted(Path("/usr/share/omarchy/themes").glob("*/backgrounds/[0-9]*.webp"))[:50]
assert images
before, after = [compare(binary, images) for binary in sys.argv[1:]]
for file, old, new in zip(images, before, after):
    assert old == new, (file, old, new)
print("Matched", len(images), "wallpapers,", sum(map(len, after)), "colors")

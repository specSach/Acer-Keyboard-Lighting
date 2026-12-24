"""Compare Linux CPU bursts in identical, transient user units (no LEDs)."""
import os
from pathlib import Path
import statistics
import subprocess
import sys
import time


def sample(binary):
    name = f"acer-kbd-bench-{os.getpid()}.service"
    cmd = ["systemd-run", "--user", "--pipe", "--wait", "--collect", "--quiet",
           "--unit", name, "--working-directory", str(Path.cwd()), "dbus-run-session",
           "--", "python3", "tests/events_bench.py", str(Path(binary).resolve())]
    with subprocess.Popen(cmd) as child:
        group = Path("/sys/fs/cgroup") / f"user.slice/user-{os.getuid()}.slice/user@{os.getuid()}.service/app.slice" / name
        samples = []
        while child.poll() is None:
            try:
                used = int((group / "cpu.stat").read_text().split()[1])
                samples.append((time.monotonic(), used))
            except FileNotFoundError:
                pass
            time.sleep(.01)
        assert child.returncode == 0
    assert samples, "unit cgroup not found"
    # Exclude interpreter and bus startup and shutdown. Sliding windows
    # include the bus and event generator, but not this sampling process.
    samples = [(t, cpu) for t, cpu in samples if samples[0][0] + 1 < t < samples[-1][0] - 1]
    print(binary, "one-core CPU % (mean, p95, p99, max)", flush=True)
    for ms in (20, 50, 100, 1000):
        begin = 0
        values = []
        for end, (t, cpu) in enumerate(samples):
            while begin < end and t - samples[begin + 1][0] >= ms / 1000:
                begin += 1
            dt = t - samples[begin][0]
            if dt >= ms / 1000:
                values.append((cpu - samples[begin][1]) / (10000 * dt))
        qs = statistics.quantiles(values, n=100)
        print(ms, *(round(x, 2) for x in (statistics.mean(values), qs[94], qs[98], max(values))), flush=True)


for executable in sys.argv[1:]:
    sample(executable)

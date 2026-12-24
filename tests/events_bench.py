"""Run with dbus-run-session -- python3 tests/events_bench.py BINARY [COUNT].

Independent power events, an isolated profile, LEDs disabled. Linux wait4
includes the CPU time of the children reaped by the monitor.
"""
import json
import os
from pathlib import Path
import select
import statistics
import subprocess
import sys
import tempfile
import time

import dbus
import dbus.lowlevel


bus = dbus.SessionBus()
assert bus.request_name("org.freedesktop.UPower", dbus.bus.NAME_FLAG_DO_NOT_QUEUE) == 1
count = int(sys.argv[2]) if len(sys.argv) > 2 else 100
with tempfile.TemporaryDirectory() as home:
    env = dict(os.environ, HOME=home, XDG_CONFIG_HOME=home, XDG_CACHE_HOME=home,
               XDG_RUNTIME_DIR=home, DBUS_SYSTEM_BUS_ADDRESS=os.environ["DBUS_SESSION_BUS_ADDRESS"])
    root = Path(home) / "acer-kbd"
    root.mkdir()
    profile = json.loads(subprocess.check_output([sys.argv[1], "mode"], env=env))
    profile["enabled"] = False
    profile["power"]["enabled"] = True
    (root / "profile.json").write_text(json.dumps(profile))
    proc = subprocess.Popen([sys.argv[1], "power", "watch"], stdout=subprocess.PIPE, env=env)
    task = Path("/proc") / str(proc.pid)
    latencies = []
    try:
        for i in range(count + 1):
            start = time.monotonic()
            if i:
                msg = dbus.lowlevel.SignalMessage("/org/freedesktop/UPower/devices/DisplayDevice",
                    "org.freedesktop.DBus.Properties", "PropertiesChanged")
                msg.append("org.freedesktop.UPower.Device",
                           {"Percentage": dbus.Double(45 + i % 2, variant_level=1)}, [],
                           signature="sa{sv}as")
                bus.send_message(msg)
                bus.flush()
            assert select.select([proc.stdout], [], [], 4)[0]
            row = json.loads(proc.stdout.readline())
            assert not row["enabled"] and row["effective_brightness"] == 0
            if i:
                latencies.append(1000 * (time.monotonic() - start))
        print([line for line in (task / "smaps_rollup").read_text().splitlines()
               if line.startswith(("Pss:", "Pss_Anon:"))])
    finally:
        if proc.poll() is not None:
            raise RuntimeError(f"monitor exited with {proc.returncode}")
        proc.terminate()
        _, status, usage = os.wait4(proc.pid, 0)
        proc.returncode = os.waitstatus_to_exitcode(status)
    print("events", count, "CPU ms", round((usage.ru_utime + usage.ru_stime)*1000, 2),
          "context switches", usage.ru_nvcsw + usage.ru_nivcsw, "minor faults", usage.ru_minflt,
          "latency incl. debounce ms median/max", round(statistics.median(latencies), 1),
          round(max(latencies), 1))

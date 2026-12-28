"""Exercise migration, palette selection and the event listener on a private bus."""

import json
import os
from pathlib import Path
import select
import subprocess
import sys
import tempfile
import time

import dbus
import dbus.lowlevel


binary = Path(sys.argv[1]).resolve()


def command(*args):
    return json.loads(subprocess.check_output([binary, *args], env=env, timeout=8))


def event(path, interface, name, signature, *args):
    message = dbus.lowlevel.SignalMessage(path, interface, name)
    message.append(*args, signature=signature)
    bus.send_message(message)
    bus.flush()


def check_update():
    assert select.select([monitor.stdout], [], [], 5)[0], "missing power update"
    result = json.loads(monitor.stdout.readline())
    assert not result["enabled"] and result["effective_brightness"] == 0


with tempfile.TemporaryDirectory() as home:
    config = Path(home) / ".config"
    env = dict(os.environ, HOME=home, XDG_CONFIG_HOME=str(config), XDG_RUNTIME_DIR=home, XDG_CACHE_HOME=home,
               DBUS_SYSTEM_BUS_ADDRESS=os.environ["DBUS_SESSION_BUS_ADDRESS"])
    current = Path(home) / ".local/state/omarchy/current"
    current.mkdir(parents=True)
    (current / "background").write_bytes(b"P6\n2 1\n255\n\xff\x00\x00\x00\x40\xff")
    profile = config / "acer-kbd/profile.json"
    profile.parent.mkdir(parents=True)
    profile.write_text(json.dumps(dict(mode="wallpaper", brightness=42, enabled=False,
                                       color="#ff0000", manual_color="#abcdef")))
    colors = command("preview", "algorithms")["colors"]
    assert len(colors) == 6
    cache = Path(home) / "acer-kbd/palettes-v2.json"
    stamp = cache.stat().st_mtime_ns
    assert command("preview", "algorithms")["colors"] == colors
    assert cache.stat().st_mtime_ns == stamp
    (current / "copy").write_bytes((current / "background").read_bytes())
    (current / "copy").replace(current / "background")
    assert command("preview", "algorithms")["cached"], "theme copy should reuse the palette"
    (current / "background").write_bytes(b"P6\n2 1\n255\n\x00\xff\x00\x00\xff\x00")
    colors = command("preview", "algorithms")["colors"]
    assert colors["vibrant"] == "#00ff00" and len(json.loads(cache.read_bytes())) == 2
    cache.write_text("{")
    assert command("preview", "algorithms")["colors"] == colors
    assert len(json.loads(cache.read_bytes())) == 1
    (profile.parent / "interface.json").write_text('{"restore":false}')
    original = profile.read_bytes()
    subprocess.run([binary, "login"], env=env, check=True, timeout=3)
    assert profile.read_bytes() == original
    backups = profile.parent / "backups"
    saved = list(backups.glob("*.json"))
    assert len(saved) == 1 and not json.loads(saved[0].read_bytes())["lighting"]["enabled"]
    subprocess.run([binary, "login"], env=env, check=True, timeout=3)
    assert list(backups.glob("*.json")) == saved
    interface = profile.parent / "interface.json"
    interface.write_bytes(b'{damaged')
    (backups / "version").write_text("older")
    subprocess.run([binary, "login"], env=env, check=True, timeout=3)
    assert profile.read_bytes() == original
    assert not json.loads(interface.read_bytes())["restore"]
    assert next(profile.parent.glob("damaged-interface-*.json")).read_bytes() == b'{damaged'
    assert len(list(backups.glob("*.json"))) == 2
    for name, color in colors.items():
        s = command("algorithm", name)
        assert s["color"] == color and s["version"] == 2
        assert s["brightness"] == 42 and not s["enabled"] and s["manual_color"] == "#abcdef"
    before = profile.read_bytes()
    for args in [("power", "low", "10", "20"), ("transition", "duration", "3001")]:
        r = subprocess.run([binary, *args], env=env, capture_output=True, timeout=3)
        assert r.returncode == 1 and profile.read_bytes() == before

    s = command("mode")
    s["automation"].update(idle=True, lock=True, display=True, sleep=True)
    profile.write_text(json.dumps(s))
    stamp = profile.stat().st_mtime_ns
    command("session", "2", "1", "1")
    assert command("mode")["state"]["sleeping"]
    fresh = dict(env, XDG_RUNTIME_DIR=str(Path(home) / "new-session"))
    Path(fresh["XDG_RUNTIME_DIR"]).mkdir()
    restarted = json.loads(subprocess.check_output([binary, "mode"], env=fresh, timeout=3))
    assert not restarted["state"]["sleeping"] and not restarted["state"]["locked"]
    assert restarted["state"]["idle"] == 0 and not restarted["enabled"]
    assert not command("resume", "0", "0", "0")["enabled"]
    assert not command("mode")["state"]["sleeping"]
    assert profile.stat().st_mtime_ns == stamp, "session state rewrote user preferences"
    s["automation"].update(idle=False, lock=False, display=False, sleep=False)
    profile.write_text(json.dumps(s))

    bus = dbus.SessionBus()
    bus.request_name("org.freedesktop.UPower")
    bus.request_name("org.freedesktop.login1")
    s = command("mode")
    s["power"]["enabled"] = True
    profile.write_text(json.dumps(s))
    with subprocess.Popen([binary, "power", "watch"], stdout=subprocess.PIPE, env=env) as monitor:
        try:
            check_update()
            event("/org/freedesktop/UPower/devices/DisplayDevice",
                  "org.freedesktop.DBus.Properties", "PropertiesChanged", "sa{sv}as",
                  "org.freedesktop.UPower.Device", {"Percentage": dbus.Double(40, variant_level=1)}, [])
            check_update()
            event("/org/freedesktop/login1", "org.freedesktop.login1.Manager",
                  "PrepareForSleep", "b", False)
            check_update()
            assert not select.select([monitor.stdout], [], [], .6)[0], "duplicate resume update"
        finally:
            monitor.terminate()
            monitor.wait(timeout=3)
    s["power"]["enabled"] = False
    clock = time.localtime()
    minute = clock.tm_hour * 60 + clock.tm_min
    s["automation"].update(night=True, start=(minute + 60) % 1440, end=(minute + 120) % 1440)
    profile.write_text(json.dumps(s))
    with subprocess.Popen([binary, "power", "watch"], stdout=subprocess.PIPE, env=env) as monitor:
        try:
            check_update()
            for percent in range(50, 70):
                event("/org/freedesktop/UPower/devices/DisplayDevice",
                      "org.freedesktop.DBus.Properties", "PropertiesChanged", "sa{sv}as",
                      "org.freedesktop.UPower.Device", {"Percentage": dbus.Double(percent, variant_level=1)}, [])
            assert not select.select([monitor.stdout], [], [], .6)[0], "disabled power policy woke worker"
            event("/org/freedesktop/login1", "org.freedesktop.login1.Manager",
                  "PrepareForSleep", "b", False)
            check_update()
        finally:
            monitor.terminate()
            monitor.wait(timeout=3)
print("Profile migration, all algorithms, UPower and resume signals passed")

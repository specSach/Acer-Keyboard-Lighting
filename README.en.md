<img src="docs/images/icon.png" width="80" alt="">

# Acer Keyboard Lighting

[Русский](README.md) · **English** · [Releases](https://github.com/specSach/Acer-Keyboard-Lighting/releases/latest)

Single-zone RGB backlight control for the Acer Aspire A715-59G (RTH, BIOS V1.16) on Omarchy.
Open **Keyboard Lighting** from the launcher or run `acer-kbd open`.

**[Version 1.0.0](https://github.com/specSach/Acer-Keyboard-Lighting/releases/tag/v1.0.0)** · [Changelog](CHANGELOG.md)

![Manual color and brightness controls](docs/images/lighting-en.png)

## Install or update on Arch Linux (x86_64)

The hardware helper checks the laptop model, board and ACPI DSDT checksum before sending commands. A different firmware revision may be incompatible. Install matching kernel headers for `acpi_call-dkms` first, e.g. `linux-omarchy-headers` for `linux-omarchy`.

Export settings in your old version for rollback, stop active effects and close the window. Download the package and `SHA256SUMS` from the same release. For v1.0.0, run this from the download directory:

```sh
sha256sum -c SHA256SUMS && sudo pacman -U ./acer-kbd-1.0.0-1-x86_64.pkg.tar.zst
```

After installation, run as your desktop user:

```sh
systemctl --user daemon-reload
systemctl --user enable --now acer-kbd-sync.path
systemctl --user try-restart acer-kbd-power.service
acer-kbd status
acer-kbd open
```

Updates preserve your profiles. Use **Settings** to export a backup or check the controller connection. If the firmware reports power but the keyboard stays dark, try **Restore lighting**.

If an effect stops unexpectedly, check diagnostics and press **Apply** on the Effects page to retry. A corrupt `interface.json` is preserved as `damaged-interface-*.json` on launch. Preferences are recovered from the latest valid backup or defaults, with **Restore lighting at login** disabled until you re-enable it.

## Controls

Run `acer-kbd quick` for compact controls. `Ctrl+Z` undoes a lighting edit unless another window has superseded it. The editor supports approximate white temperatures (2000–9000 K). Calibration offers brightness gamma and a lower bound that respects power limits.

![Quick controls](docs/images/quick-en.png)

**Automation:** use the laptop panel as a brightness cap via `intel_backlight` events. Up to eight rules apply a saved profile’s manual color and brightness cap; the first matching interval wins. Overnight rules belong to the day they start. Local sunset/sunrise uses coordinates in tenths of a degree. Twilight ramps the night limit in minute steps. `acer-kbd timer 30` schedules a one-shot Off via user systemd; `acer-kbd timer 0` cancels it.

**Recovery:** five snapshots are retained in `~/.config/acer-kbd/backups/`. An existing profile is backed up on the first launch or login after a version change, before import and before resetting. If the lighting profile is corrupt, **Restore last backup** preserves the damaged file and leaves the keyboard off. Use an export from your previous version to downgrade. **Check for updates** contacts GitHub only on request. `acer-kbd performance` measures three seconds of CPU usage and current cgroup memory for the active service and helper.

- **Lighting:** choose Manual, Theme or Wallpaper. Returning to Manual restores your previous color. Off keeps your settings. The keyboard picture shows the requested output, not a sensor reading.
- **Edit color:** available only in Manual. Use the color plane, screen picker (`hyprpicker`), HEX or RGB. Only Apply changes the LEDs and adds a recent color. Copying HEX and saving favorites remain available in automatic modes.
- **Wallpaper:** compare six algorithms. If a distinct color cannot be found, the theme or last available color is used. **Reanalyze** bypasses the cache. Pin a favorite to override the algorithm for the current wallpaper; unpin it to resume automatic selection. Saturation, minimum saturation, intensity and temperature affect unpinned automatic colors only.
- **Transitions:** adjust the curve and duration (300–3000 ms). **On screen** is a simulation. **Test on keyboard** changes the LEDs and returns to the original color.
- **Power:** optional AC and battery profiles override manual brightness. Low and critical rules apply on battery, with a three-point recovery margin. Manual Off takes precedence.
- **Profiles:** save, apply, rename, duplicate, delete or transfer individual profiles as JSON. Importing one does not apply it or replace a profile of the same name. Enable separate settings for the current theme before editing its mode, manual color, algorithm or brightness. Unlink to return to the general settings.
- **Automation:** optionally dim and switch off after two idle intervals measured from the last input, limit brightness at night (local time, including across midnight), warm night colors, and switch off while locked or asleep. Automatic limits never raise brightness; unlocking or resuming cannot undo a manual Off. Power, transitions and device calibration remain global across theme changes.
- **Settings:** switch between System, English and Русский, adjust previews, animations, window size and login restoration. Calibrate RGB for all modes, test white briefly, run diagnostics or clear palettes on demand. A full `.json` backup includes profiles, wallpaper and theme links, automation and interface preferences. Older backups are accepted. Full import replaces these settings.

The app follows the desktop theme. System language follows Omarchy, with English as fallback. Lighting and interface preferences are in `~/.config/acer-kbd/profile.json` and `interface.json`.

| Key | Action |
| --- | --- |
| Alt+1 … Alt+9 | Lighting, Wallpaper, Transitions, Power, Settings, Profiles, Automation, Palette studio, Effects |
| 1 / 2 / 3 | Manual, Theme, Wallpaper |
| C | Edit color in Manual |
| Ctrl+Space | Toggle lighting |
| Tab / arrows | Move between controls / adjust a slider |
| Esc | Dismiss dialog |
| ? / Q | Show shortcuts / quit |

## Palette studio

![Image, six swatches and keyboard preview](docs/images/studio-en.png)

Press `Alt+8` and choose **Open image**. Select a local PNG, JPEG or WebP (up to 32 MiB, 24 megapixels and 16,384 pixels per side). The studio suggests up to six distinct shades, skipping transparent and nearly black pixels.

Compare swatches on the keyboard preview, copy a HEX value or save a favorite in any mode. Selecting a swatch does not change the LEDs or the desktop wallpaper. **Apply** is available only in Manual. If necessary, press `1` first to restore the previous manual color, then apply your selection.

Only the latest thumbnail, file name and colors are kept in memory. Use `×` to clear the preview. The image and path are not added to the lighting profile or wallpaper cache.

## Effects

Open **Effects** (`Alt+9`). Use **On screen** to simulate one cycle. **Start effect** runs it on the keyboard, **Apply** updates it, and **Stop effect** returns to the current static color. All keys share one color at a time.

![Aurora with an adaptive 35-second cycle](docs/images/effects-en.png)

- **Breathing** follows the current color. Set the minimum below the effective brightness to see the pulse.
- **Gradient** blends 2–10 ordered colors from HEX, favorites or the current studio palette.
- **Wallpaper** selects distinct hues from the full image or a horizontal third, falling back to algorithm results for a single hue and static lighting if no palette is available.
- **Rainbow**, **Aurora**, **Sunset**, **Ocean** and **Candle** are built-in sequences.

- **Cyberpunk, Sakura, Forest, Arctic, Neon, Lava and Space** are additional palettes. Random generates an editable gradient. Drag colors or use the arrows to reorder; a 2× segment lasts twice as long as a 1× segment. Save up to 24 named palettes.

Cycles last 5–120 seconds. Eco samples at 2 Hz and backs off according to CPU time per write. Adaptive samples at 5 or 10 Hz depending on cycle length and palette size, Smooth at 20 Hz. Repeated RGB values are skipped. These are software effects: active animation requires recurring ACPI writes. Save a profile after applying the effect to keep it as a preset.

Effects are off by default. They run with the window closed and pause on idle (60 seconds or the configured dim threshold), display power-off, sleep and critical battery. On battery they default to static lighting. Manual Off and brightness limits take priority.

## Command line

```sh
acer-kbd info                         # Profile, power and effective brightness
acer-kbd status                       # Firmware power level
acer-kbd mode wallpaper               # manual, theme, wallpaper
acer-kbd preview algorithms           # Inspect without changing lighting
acer-kbd algorithm vibrant            # dominant, vibrant, average, muted, dark-vibrant, complementary
acer-kbd effect aurora                # breathing, gradient, rainbow, wallpaper, aurora, sunset, ocean, candle
acer-kbd effect off                   # on resumes the saved effect
acer-kbd set '#7293ed' 35%
acer-kbd off                          # on, off, restore
acer-kbd transition duration 1000
acer-kbd transition easing ease-in-out
acer-kbd power battery 60%
acer-kbd power low 30% 30%
acer-kbd power critical 15% off
acer-kbd power on                     # on, off, reset
acer-kbd --help
```

## Build and install

```sh
sudo pacman -S --needed base-devel git
git clone https://github.com/specSach/Acer-Keyboard-Lighting.git
cd Acer-Keyboard-Lighting
bin/install
```

`acer-kbd-sync.path` watches desktop changes even when the window is closed. The lower-priority job waits for a stable selection before applying it. WebP stills use a bounded in-process decoder, with FFmpeg for videos, unsupported images and fallback. Up to 128 palettes and file identities are cached in `$XDG_CACHE_HOME/acer-kbd` (normally `~/.cache/acer-kbd`); no images are stored there.

`acer-kbd-power.service` runs for enabled effects, power or automation rules. It listens to UPower, logind, Wayland idle notifications and scheduled clock boundaries. In **Follow display** mode the service subscribes to Wayland output power notifications. It fades out when the last display turns off and restores on the first display wake, including before password entry. Without output power support it falls back to **On lock**. For Omarchy locks that do not publish `LockedHint`, the service watches Quickshell lock transition messages and confirms the state through `omarchy-shell lock isLocked`. It does not read keystrokes or poll the desktop. All new rules start disabled.

Build dependencies include `wayland-protocols`, `wayland`, `libwebp`, `libjpeg-turbo`, FFmpeg and the Qt 6 development tools. The studio uses `qt6-imageformats` for WebP. `python3 tests/bench.py target/release/acer-kbd` measures cold/warm previews and 60 seconds of software-rendered idle time in a temporary profile. `ACER_KBD_STRESS=1 bin/test --offline` also exercises 100 section changes, 20 mode switches, 50 editor cycles and a hidden window.

`bin/install` runs `makepkg -fsi` as your regular user to resolve dependencies, build, test and install the package. For development, run `bin/build` followed by `bin/test`.

To remove, first stop any active effect with `acer-kbd effect off`, then run:

```sh
systemctl --user disable --now acer-kbd-sync.path
systemctl --user stop acer-kbd-power.service
sudo pacman -R acer-kbd
```

### Power transitions (0.8.1)

Fade-in and fade-out use the selected curve and either the shared duration or separate 300–3000 ms durations. Sleep fades are capped at 400 ms. A canceled transition records the last acknowledged RGB frame. Zero is reserved for hardware output. User profiles still require a non-black color and 1–100% brightness.

Sleep automation uses logind's delay inhibitor and reinitializes the controller on resume. Transient failures are retried with bounded backoff. Login restoration applies after a new desktop session starts; firmware lighting before login is outside the app's control. The firmware power reading cannot confirm visible LED output. **Restore lighting** reapplies the current profile without overriding manual Off.

Session limits, power tier and interrupted frames live under `$XDG_RUNTIME_DIR/acer-kbd/` when available. They are invalidated on profile replacement and disappear when the runtime directory is removed.

### Performance (0.8.2)

The monitor runs one serialized Rust worker on demand. New events replace the pending target. Only changes to subscriptions or timer deadlines require a service restart. The desktop sync job uses a separate unprivileged executable without Qt. Privileged ACPI access still goes through the verified helper. On Linux, child completion and transition cancellation use pidfd and inotify, with bounded fallback waits.

The comparison scripts use temporary profiles with lighting disabled. Run from the repository root in an Omarchy session. `old` is the path to the previous client binary.

```sh
dbus-run-session -- python3 tests/events_bench.py target/release/acer-kbd
python3 tests/peaks.py "$old" target/release/acer-kbd
python3 tests/wallpapers.py "$old" target/release/acer-kbd
python3 tests/sync_bench.py "$old" target/release/acer-kbd-sync
ACER_KBD_STRESS=full bin/test --offline
```

`peaks.py` samples a transient user cgroup, including the private bus and event generator. It excludes the first and last second and reports percentages of one logical CPU. `events_bench.py` measures process CPU including reaped children. `sync_bench.py` compares up to 50 desktop backgrounds with cold and warm caches. The full offscreen UI run exercises 500 page changes, 100 mode changes, 100 editor cycles and a five-minute hidden window.

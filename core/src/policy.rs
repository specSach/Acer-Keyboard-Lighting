use crate::{
    Color, Failure, Level, Mode, Profile, Settings, palette, power::Power, transition::Transition,
};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, path::Path};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Automation {
    pub panel: bool,
    pub solar: bool,
    pub latitude: i16,
    pub longitude: i16,
    pub twilight: u8,
    pub shutdown: bool,
    pub login_ms: u16,
    pub wake_ms: u16,
    pub periods: bool,
    pub idle: bool,
    pub dim_after: u16,
    pub off_after: u16,
    pub dim_level: Level,
    pub lock: bool,
    pub display: bool,
    pub sleep: bool,
    pub night: bool,
    pub start: u16,
    pub end: u16,
    pub limit: Level,
    pub warm: bool,
}

impl Default for Automation {
    fn default() -> Self {
        Self {
            panel: false,
            solar: false,
            latitude: 0,
            longitude: 0,
            twilight: 0,
            shutdown: false,
            login_ms: 0,
            wake_ms: 0,
            periods: false,
            idle: false,
            dim_after: 30,
            off_after: 120,
            dim_level: Level(15),
            lock: false,
            display: false,
            sleep: false,
            night: false,
            start: 1320,
            end: 420,
            limit: Level(20),
            warm: false,
        }
    }
}

impl Automation {
    pub fn valid(self) -> bool {
        (5..=3599).contains(&self.dim_after)
            && self.dim_after < self.off_after
            && self.off_after <= 3600
            && self.start < 1440
            && self.end < 1440
            && self.start != self.end
            && self.twilight <= 120
            && (-900..=900).contains(&self.latitude)
            && (-1800..=1800).contains(&self.longitude)
            && [self.login_ms, self.wake_ms]
                .iter()
                .all(|v| *v == 0 || (300..=3000).contains(v))
    }
    pub fn watch(self) -> bool {
        self.idle
            || self.lock
            || self.sleep
            || self.night
            || self.panel
            || self.shutdown
            || self.periods
    }
    pub(crate) fn at_night(self, minute: u16) -> bool {
        self.night
            && if self.start < self.end {
                (self.start..self.end).contains(&minute)
            } else {
                minute >= self.start || minute < self.end
            }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct State {
    pub panel: Option<Level>,
    pub scheduled: Option<Profile>,
    pub depth: u8,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub effect_paused: bool,
    pub idle: u8,
    pub locked: bool,
    pub sleeping: bool,
    pub night: bool,
    pub pinned: Option<Color>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Correction {
    pub gamma: u16,
    pub floor: Level,
    pub saturation: u8,
    pub minimum: u8,
    pub intensity: Level,
    pub temperature: i8,
    pub rgb: [Level; 3],
}

impl Default for Correction {
    fn default() -> Self {
        Self {
            gamma: 100,
            floor: Level(1),
            saturation: 100,
            minimum: 0,
            intensity: Level::FULL,
            temperature: 0,
            rgb: [Level::FULL; 3],
        }
    }
}

impl Correction {
    pub fn valid(self) -> bool {
        self.saturation <= 200
            && self.minimum <= 100
            && (-100..=100).contains(&self.temperature)
            && (100..=300).contains(&self.gamma)
    }
    pub(super) fn apply(self, color: Color, automatic: bool, warm: bool) -> Color {
        self.tint(color, automatic, if warm { 100 } else { 0 })
    }
    pub(super) fn tint(self, color: Color, automatic: bool, depth: u8) -> Color {
        let mut channels = color.0.map(f64::from);
        let mut temperature = 0.0;
        if automatic {
            let peak = channels.into_iter().fold(0., f64::max);
            let range = peak - channels.into_iter().fold(255., f64::min);
            if range > 0. {
                let target = (range * self.saturation as f64 / 100.)
                    .clamp(peak * self.minimum as f64 / 100., peak);
                channels = channels.map(|v| peak - (peak - v) * target / range);
            }
            channels = channels.map(|v| v * self.intensity.get() as f64 / 100.);
            temperature = self.temperature as f64 / 200.;
        }
        if depth != 0 {
            temperature = (temperature + 0.0035 * f64::from(depth)).min(0.75);
        }
        channels[0] *= 1. + temperature.min(0.);
        channels[1] *= 1. - temperature.abs() * 0.4;
        channels[2] *= 1. - temperature.max(0.);
        let mut rgb =
            std::array::from_fn(|i| (channels[i] * self.rgb[i].get() as f64 / 100.).round() as u8);
        if rgb == [0; 3] {
            let i = (0..3)
                .max_by(|&a, &b| channels[a].total_cmp(&channels[b]))
                .unwrap();
            rgb[i] = 1;
        }
        Color(rgb)
    }
}

impl Settings {
    pub fn output_color(self) -> Color {
        self.correction.tint(
            self.state.scheduled.unwrap_or(self.profile).color,
            self.state.scheduled.is_none()
                && self.mode != Mode::Manual
                && self.state.pinned.is_none(),
            self.warmth(),
        )
    }
    pub(crate) fn warmth(self) -> u8 {
        if !self.state.night || !self.automation.warm {
            0
        } else if self.automation.twilight == 0 {
            100
        } else {
            self.state.depth.min(100)
        }
    }
    // Only the subscriptions and timer deadlines are fixed for the lifetime
    // of the monitor. Brightness, colors and thresholds are loaded per event.
    pub(crate) fn subscriptions(self) -> impl PartialEq {
        let a = self.automation;
        (
            self.effect.enabled,
            (
                a.panel,
                a.shutdown,
                a.periods,
                (a.night && a.solar).then_some((a.latitude, a.longitude)),
                a.night.then_some(a.twilight),
            ),
            self.power.enabled,
            a.idle.then_some((a.dim_after, a.off_after)),
            a.lock.then_some(a.display),
            a.sleep,
            a.night.then_some((a.start, a.end)),
        )
    }

    pub fn monitor(self) -> bool {
        self.effect.enabled || self.power.enabled || self.automation.watch()
    }
    pub(super) fn constrained(self, mut brightness: Level) -> Option<Profile> {
        let a = self.automation;
        let state = self.state;
        if state.sleeping || state.locked || state.idle == 2 {
            return None;
        }
        if let Some(p) = state.scheduled {
            brightness.0 = brightness.0.min(p.brightness.0);
        }
        if let Some(level) = state.panel {
            brightness.0 = brightness.0.min(level.0);
        }
        if state.idle == 1 {
            brightness.0 = brightness.0.min(a.dim_level.0);
        }
        if state.night {
            let depth = if a.twilight == 0 {
                100
            } else {
                state.depth.min(100)
            };
            brightness.0 = brightness
                .0
                .min(100 - ((100 - a.limit.0) as u16 * depth as u16 / 100) as u8);
        }
        if self.correction.gamma != 100 {
            let v = (100. * (brightness.0 as f64 / 100.).powf(self.correction.gamma as f64 / 100.))
                .round() as u8;
            brightness.0 = v.max(self.correction.floor.0).min(brightness.0);
        }
        Some(Profile {
            brightness,
            color: self.output_color(),
        })
    }
}

// A preset never includes transient state, power switch or device calibration.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Preset {
    #[serde(default, skip_serializing_if = "crate::effects::Effect::is_default")]
    pub effect: crate::effects::Effect,
    pub mode: Mode,
    pub manual: Color,
    pub brightness: Level,
    pub algorithm: palette::Algorithm,
    pub transition: Transition,
    pub power: Power,
}

impl From<Settings> for Preset {
    fn from(s: Settings) -> Self {
        Self {
            effect: s.effect,
            mode: s.mode,
            manual: s.manual_color.unwrap_or(s.profile.color),
            brightness: s.profile.brightness,
            algorithm: s.wallpaper.algorithm,
            transition: s.transition,
            power: s.power,
        }
    }
}

impl Preset {
    fn use_colors(self, s: &mut Settings) {
        s.mode = self.mode;
        s.profile.brightness = self.brightness;
        s.wallpaper.algorithm = self.algorithm;
        s.manual_color = (self.mode != Mode::Manual).then_some(self.manual);
        if self.mode == Mode::Manual {
            s.profile.color = self.manual;
            s.source = Some(Mode::Manual);
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Library {
    pub periods: Vec<crate::schedule::Period>,
    pub profiles: BTreeMap<String, Preset>,
    pub themes: BTreeMap<String, Preset>,
    pub pins: BTreeMap<String, Color>,
    pub fallback: Option<Preset>,
    pub bound: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Document {
    #[serde(flatten)]
    pub lighting: Settings,
    #[serde(default)]
    pub library: Library,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "op", rename_all = "kebab-case", deny_unknown_fields)]
pub enum Edit {
    #[serde(skip)]
    Undo {
        before: Box<Document>,
        after: Box<Document>,
    },
    Wallpaper {
        value: palette::Wallpaper,
    },
    Periods {
        value: Vec<crate::schedule::Period>,
    },
    Import {
        name: String,
        preset: Preset,
    },
    Save {
        name: String,
    },
    Rename {
        name: String,
        to: String,
    },
    Duplicate {
        name: String,
        to: String,
    },
    Delete {
        name: String,
    },
    Use {
        name: String,
    },
    Bind {
        theme: String,
    },
    Unbind {
        theme: String,
    },
    Pin {
        key: String,
        color: Color,
    },
    Unpin {
        key: String,
    },
    Automation {
        value: Automation,
    },
    Correction {
        value: Correction,
    },
    Effect {
        value: crate::effects::Effect,
    },
}

pub fn theme(current: Option<&Path>) -> String {
    current
        .and_then(|d| fs::read_to_string(d.join("theme.name")).ok())
        .unwrap_or_default()
        .trim()
        .to_owned()
}

pub fn wallpaper_key(current: Option<&Path>) -> Option<String> {
    let dir = current?;
    let path = dir.join("background").canonicalize().ok()?;
    if let Ok(relative) = path.strip_prefix(dir.join("theme")) {
        Some(format!("{}:{}", theme(current), relative.to_str()?))
    } else {
        Some(path.to_str()?.to_owned())
    }
}

fn name_ok(name: &str, limit: usize) -> bool {
    !name.is_empty()
        && name.trim() == name
        && name.len() <= limit
        && !name.chars().any(char::is_control)
}

impl Library {
    pub fn valid(&self) -> bool {
        self.profiles.len() <= 32
            && self.periods.len() <= 8
            && self
                .periods
                .iter()
                .all(|p| p.valid() && self.profiles.contains_key(&p.name))
            && self.themes.len() <= 64
            && self.pins.len() <= 128
            && self.bound.is_some() == self.fallback.is_some()
            && self
                .bound
                .as_ref()
                .is_none_or(|key| self.themes.contains_key(key))
            && self
                .profiles
                .keys()
                .chain(self.themes.keys())
                .all(|n| name_ok(n, 128))
            && self.pins.keys().all(|n| name_ok(n, 1024))
            && self
                .profiles
                .values()
                .chain(self.themes.values())
                .chain(self.fallback.iter())
                .all(|p| p.power.valid() && p.transition.valid() && p.effect.valid())
    }
}

impl Document {
    pub fn valid(&self) -> bool {
        self.lighting.valid()
            && self.library.valid()
            && self.lighting.automation.periods != self.library.periods.is_empty()
    }
    pub fn read() -> Result<Self, Failure> {
        Self::load_from(&crate::config_dir().ok_or(Failure::IoError)?)
    }

    pub(super) fn select_theme(&mut self, current: Option<&Path>) -> bool {
        let lib = &mut self.library;
        if lib.themes.is_empty() && lib.bound.is_none() {
            return false;
        }
        let key = theme(current);
        let next = lib.themes.contains_key(&key).then_some(key);
        if lib.bound == next {
            return false;
        }
        if let Some(base) = lib.fallback.take() {
            base.use_colors(&mut self.lighting);
        }
        if let Some(key) = &next {
            lib.fallback = Some(self.lighting.into());
            lib.themes[key].use_colors(&mut self.lighting);
        }
        lib.bound = next;
        true
    }

    pub(super) fn prepare(&mut self, current: Option<&Path>, mode: Mode) {
        self.scheduled();
        let s = &mut self.lighting;
        s.state.effect_paused &= s.effect.enabled;
        if !s.automation.idle {
            s.state.idle = 0;
        }
        s.state.locked &= s.automation.lock;
        s.state.sleeping &= s.automation.sleep || s.automation.shutdown;
        s.state.pinned = if mode == Mode::Wallpaper && !self.library.pins.is_empty() {
            wallpaper_key(current).and_then(|k| self.library.pins.get(&k).copied())
        } else {
            None
        };
    }

    pub(super) fn edit(&mut self, edit: Edit, current: Option<&Path>) -> Result<(), Failure> {
        if let Edit::Undo { before, after } = edit {
            // This comparison runs under profile.lock. Another window or CLI
            // can supersede an edit, while idle and power events may not.
            if self.library != after.library
                || self.lighting.persistent() != after.lighting.persistent()
                || !before.valid()
                || self.lighting.enabled != before.lighting.enabled
            {
                return Err(Failure::InvalidInput);
            }
            let state = self.lighting.state;
            let interrupted = self.lighting.interrupted_rgb;
            let power = self.lighting.active_power;
            *self = *before;
            self.lighting.state = state;
            self.lighting.active_power = power;
            self.lighting.interrupted_rgb = interrupted;
            self.select_theme(current);
            return Ok(());
        }
        let lib = &mut self.library;
        let s = &mut self.lighting;
        let invalid = Failure::InvalidInput;
        match edit {
            Edit::Wallpaper { value } => s.wallpaper = value,
            Edit::Periods { value } => {
                s.automation.periods = !value.is_empty();
                lib.periods = value;
            }
            Edit::Automation { value } => {
                if s.automation.idle != value.idle
                    || s.automation.dim_after != value.dim_after
                    || s.automation.off_after != value.off_after
                {
                    s.state.idle = 0;
                }
                s.automation = value;
            }
            Edit::Correction { value } => s.correction = value,
            Edit::Effect { value } => s.effect = value,
            Edit::Import { name, preset } => {
                if lib.profiles.contains_key(&name) {
                    return Err(invalid);
                }
                lib.profiles.insert(name, preset);
            }
            Edit::Save { name } => {
                if lib.profiles.contains_key(&name) {
                    return Err(invalid);
                }
                lib.profiles.insert(name, (*s).into());
            }
            Edit::Use { name } => {
                let preset = *lib.profiles.get(&name).ok_or(invalid)?;
                preset.use_colors(s);
                s.transition = preset.transition;
                s.effect = preset.effect;
                s.power = preset.power;
            }
            Edit::Delete { name } => {
                lib.profiles.remove(&name).ok_or(invalid)?;
                lib.periods.retain(|p| p.name != name);
                s.automation.periods = !lib.periods.is_empty();
            }
            Edit::Rename { ref name, ref to } | Edit::Duplicate { ref name, ref to } => {
                if lib.profiles.contains_key(to) {
                    return Err(invalid);
                }
                let p = *lib.profiles.get(name).ok_or(invalid)?;
                if matches!(edit, Edit::Rename { .. }) {
                    for p in &mut lib.periods {
                        if p.name == *name {
                            p.name = to.clone();
                        }
                    }
                    lib.profiles.remove(name);
                }
                lib.profiles.insert(to.clone(), p);
            }
            Edit::Bind { theme: key } if key == theme(current) => {
                lib.themes.insert(key, (*s).into());
            }
            Edit::Unbind { theme: key } => {
                lib.themes.remove(&key).ok_or(invalid)?;
            }
            Edit::Pin { key, color }
                if lib.pins.contains_key(&key) || wallpaper_key(current).as_ref() == Some(&key) =>
            {
                lib.pins.insert(key, color);
            }
            Edit::Unpin { key } => {
                lib.pins.remove(&key).ok_or(invalid)?;
            }
            _ => return Err(invalid),
        }
        self.select_theme(current);
        self.valid().then_some(()).ok_or(invalid)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn undo_preserves_idle_and_rejects_an_external_edit() {
        let before = Document::default();
        let mut after = before.clone();
        after.lighting.profile.brightness = Level(22);
        let undo = || Edit::Undo {
            before: Box::new(before.clone()),
            after: Box::new(after.clone()),
        };
        let mut live = after.clone();
        live.lighting.state.idle = 2;
        live.edit(undo(), None).unwrap();
        assert_eq!(live.lighting.profile, before.lighting.profile);
        assert_eq!(live.lighting.state.idle, 2);
        live.lighting.enabled = false;
        assert_eq!(live.edit(undo(), None), Err(Failure::InvalidInput));
        assert!(!live.lighting.enabled);
    }
    #[test]
    fn theme_switches_and_pins_restore_the_global_manual_color() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path();
        fs::write(dir.join("theme.name"), "night").unwrap();
        fs::write(dir.join("background"), "not an image").unwrap();
        let current = Some(dir);
        let mut doc = Document::default();
        doc.lighting.mode = Mode::Manual;
        doc.lighting.profile.brightness = Level(30);
        let base = doc.lighting.profile;
        doc.edit(
            Edit::Bind {
                theme: "night".into(),
            },
            current,
        )
        .unwrap();
        doc.lighting.mode = Mode::Wallpaper;
        doc.lighting.manual_color = Some(base.color);
        doc.lighting.profile.brightness = Level(50);
        doc.library
            .themes
            .insert("night".into(), doc.lighting.into());
        let color = Color([20, 75, 120]);
        let key = wallpaper_key(current).unwrap();
        doc.edit(Edit::Pin { key, color }, current).unwrap();
        doc.prepare(current, Mode::Wallpaper);
        assert_eq!(
            doc.lighting
                .with_mode(Mode::Wallpaper, current)
                .profile
                .color,
            color
        );
        fs::write(dir.join("theme.name"), "day").unwrap();
        assert!(doc.select_theme(current));
        assert_eq!(doc.lighting.profile, base);
        assert_eq!(doc.lighting.mode, Mode::Manual);
        fs::write(dir.join("theme.name"), "night").unwrap();
        assert!(doc.select_theme(current));
        assert_eq!(doc.lighting.profile.brightness, Level(50));
        doc.edit(
            Edit::Unbind {
                theme: "night".into(),
            },
            current,
        )
        .unwrap();
        assert_eq!(doc.lighting.profile, base);
    }

    #[test]
    fn profiles_survive_serialization_and_cannot_turn_the_light_on() {
        let mut doc = Document::default();
        let name = String::from("Вечер");
        doc.lighting.profile.brightness = Level(17);
        doc.edit(Edit::Save { name: name.clone() }, None).unwrap();
        doc.edit(
            Edit::Duplicate {
                name: name.clone(),
                to: "copy".into(),
            },
            None,
        )
        .unwrap();
        doc.edit(
            Edit::Rename {
                name: "copy".into(),
                to: "other".into(),
            },
            None,
        )
        .unwrap();
        doc.edit(
            Edit::Delete {
                name: "other".into(),
            },
            None,
        )
        .unwrap();
        doc.lighting.enabled = false;
        doc.lighting.profile.brightness = Level(54);
        let bytes = serde_json::to_vec(&doc).unwrap();
        let mut saved: Document = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(saved, doc);
        saved.edit(Edit::Use { name }, None).unwrap();
        assert_eq!(saved.lighting.profile.brightness, Level(17));
        assert!(saved.lighting.effective().is_none());
    }
    #[test]
    fn overlapping_limits_never_raise_brightness_or_override_off() {
        let mut s = Settings::default();
        s.automation.night = true;
        for (t, expected) in [
            (1319, false),
            (1320, true),
            (0, true),
            (419, true),
            (420, false),
        ] {
            assert_eq!(s.automation.at_night(t), expected);
        }
        s.state.night = true;
        s.state.idle = 1;
        assert_eq!(s.effective().unwrap().brightness, Level(15));
        s.profile.brightness = Level(8);
        assert_eq!(s.effective().unwrap().brightness, Level(8));
        s.state.locked = true;
        assert!(s.effective().is_none());
        s.enabled = false;
        s.state = State::default();
        assert!(s.effective().is_none());
    }
    #[test]
    fn correction_is_non_destructive_and_manual_bypasses_saturation() {
        let mut s = Settings::default();
        s.correction.saturation = 0;
        assert_eq!(s.output_color(), Color([230; 3]));
        s.mode = Mode::Manual;
        assert_eq!(s.output_color(), s.profile.color);
        s.correction.rgb[2] = Level(50);
        assert_eq!(s.output_color(), Color([146, 84, 115]));
    }
}

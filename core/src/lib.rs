use serde::{Deserialize, Serialize};
pub mod effects;
pub mod options;
pub mod palette;
pub mod policy;
use policy::{Document, Edit};
pub mod power;
pub mod preferences;
pub mod schedule;
pub mod transition;
mod wait;
use options::Change;
use power::{Power, Supply, Tier};
use std::{
    ffi::OsStr,
    fmt,
    fs::{self, File, OpenOptions, TryLockError},
    io::{self, Write},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    process::{Child, Command, ExitStatus, Stdio},
    thread,
    time::{Duration, Instant},
};
use transition::Transition;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(try_from = "String", into = "String")]
pub struct Color([u8; 3]);

// Zero is a hardware frame, never a selectable profile color.
fn frame<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Color>, D::Error> {
    Option::<String>::deserialize(d)?
        .map(|s| Color::frame(&s).map_err(serde::de::Error::custom))
        .transpose()
}
impl Color {
    pub const DARK: Self = Self([0; 3]);
    fn frame(s: &str) -> Result<Self, Failure> {
        if s == "#000000" {
            Ok(Self::DARK)
        } else {
            Self::parse(s)
        }
    }
    pub const DEFAULT: Self = Self([146, 84, 230]);

    pub fn parse(value: &str) -> Result<Self, Failure> {
        let raw = value.strip_prefix('#').unwrap_or(value);
        if raw.len() != 6 || !raw.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err(Failure::InvalidInput);
        }
        let rgb = u32::from_str_radix(raw, 16).map_err(|_| Failure::InvalidInput)?;
        if rgb == 0 {
            return Err(Failure::Black);
        }
        let [_, r, g, b] = rgb.to_be_bytes();
        Ok(Self([r, g, b]))
    }

    pub fn scaled(self, brightness: Level) -> [u8; 3] {
        self.0.map(|channel| {
            if channel == 0 {
                0
            } else {
                // Preserve hue and never round a nonzero channel all the way off.
                ((u16::from(channel) * u16::from(brightness.get()) + 50) / 100).max(1) as u8
            }
        })
    }
}

impl fmt::Display for Color {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [r, g, b] = self.0;
        write!(f, "#{r:02x}{g:02x}{b:02x}")
    }
}

impl TryFrom<String> for Color {
    type Error = Failure;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::parse(&value)
    }
}

impl From<Color> for String {
    fn from(value: Color) -> Self {
        value.to_string()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(try_from = "u8", into = "u8")]
pub struct Level(u8);

impl Level {
    pub const FULL: Self = Self(100);

    pub fn get(self) -> u8 {
        self.0
    }

    pub fn parse(text: &str) -> Result<Self, Failure> {
        if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(Failure::InvalidInput);
        }
        Self::try_from(text.parse::<u8>().map_err(|_| Failure::InvalidInput)?)
    }
}

impl TryFrom<u8> for Level {
    type Error = Failure;
    fn try_from(value: u8) -> Result<Self, Self::Error> {
        if (1..=100).contains(&value) {
            Ok(Self(value))
        } else {
            Err(Failure::InvalidInput)
        }
    }
}

impl From<Level> for u8 {
    fn from(value: Level) -> Self {
        value.get()
    }
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
pub struct Profile {
    pub color: Color,
    pub brightness: Level,
}

impl Profile {
    pub fn output(self) -> Color {
        Color(self.color.scaled(self.brightness))
    }
}

impl Default for Profile {
    fn default() -> Self {
        Self {
            color: Color::DEFAULT,
            brightness: Level::FULL,
        }
    }
}

pub fn has_profile() -> bool {
    config_dir().is_some_and(|p| p.join("acer-kbd/profile.json").is_file())
}

fn config_dir() -> Option<PathBuf> {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
}

fn legacy_profile(data: &str) -> Option<Profile> {
    let color = data
        .lines()
        .find_map(|line| line.trim().strip_prefix("color="))?;
    Some(Profile {
        color: Color::parse(color.trim()).ok()?,
        ..Profile::default()
    })
}

fn default_enabled() -> bool {
    true
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    #[default]
    Manual,
    Theme,
    Wallpaper,
}

impl Mode {
    pub fn parse(name: &str) -> Result<Self, Failure> {
        match name {
            "manual" => Ok(Self::Manual),
            "theme" => Ok(Self::Theme),
            "wallpaper" => Ok(Self::Wallpaper),
            _ => Err(Failure::InvalidInput),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Manual => "manual",
            Self::Theme => "theme",
            Self::Wallpaper => "wallpaper",
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
pub struct Settings {
    #[serde(default)]
    pub effect: effects::Effect,
    #[serde(default)]
    pub automation: policy::Automation,
    #[serde(default)]
    pub correction: policy::Correction,
    #[serde(default)]
    pub state: policy::State,
    #[serde(default = "schema_version")]
    pub version: u8,
    #[serde(default)]
    pub transition: Transition,
    #[serde(default)]
    pub wallpaper: palette::Wallpaper,
    #[serde(default)]
    pub power: Power,
    #[serde(default)]
    pub active_power: Tier,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[serde(deserialize_with = "frame")]
    pub interrupted_rgb: Option<Color>,
    #[serde(flatten)]
    pub profile: Profile,
    #[serde(default = "default_enabled")]
    pub enabled: bool,
    // Profiles created before 0.4 are manual, even on a themed desktop.
    #[serde(default)]
    pub mode: Mode,
    #[serde(default)]
    pub manual_color: Option<Color>,
    #[serde(default)]
    pub source: Option<Mode>,
}

fn schema_version() -> u8 {
    2
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            version: schema_version(),
            effect: Default::default(),
            automation: Default::default(),
            correction: Default::default(),
            state: Default::default(),
            transition: Transition::default(),
            wallpaper: palette::Wallpaper::default(),
            power: Power::default(),
            active_power: Tier::Manual,
            interrupted_rgb: None,
            profile: Profile::default(),
            enabled: default_enabled(),
            mode: Mode::Theme,
            manual_color: None,
            source: None,
        }
    }
}

impl Settings {
    pub fn read() -> Result<Self, Failure> {
        Ok(Document::read()?.lighting)
    }

    fn valid(self) -> bool {
        self.version == schema_version()
            && self.transition.valid()
            && self.effect.valid()
            && self.power.valid()
            && self.automation.valid()
            && self.correction.valid()
            && self.state.idle <= 2
    }
    pub fn load() -> Self {
        Self::read().unwrap_or_default()
    }
}

#[derive(Serialize, Deserialize)]
struct Runtime {
    inode: u64,
    state: policy::State,
    active_power: Tier,
    #[serde(deserialize_with = "frame")]
    interrupted_rgb: Option<Color>,
}
fn runtime_path(app: &Path) -> Option<PathBuf> {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut hash = DefaultHasher::new();
    app.hash(&mut hash);
    let root = PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR")?);
    root.is_absolute()
        .then(|| root.join(format!("acer-kbd/state-{:x}.json", hash.finish())))
}
fn inode(app: &Path) -> io::Result<u64> {
    use std::os::unix::fs::MetadataExt;
    Ok(app.join("profile.json").metadata()?.ino())
}
impl Settings {
    fn persistent(mut self) -> Self {
        self.state = Default::default();
        self.active_power = Tier::Manual;
        self.interrupted_rgb = None;
        self
    }
}
impl Document {
    fn commit(&self, old: &Self, app: &Path) -> io::Result<()> {
        let Some(path) = runtime_path(app) else {
            return self.save_to(app);
        };
        let lighting = self.lighting.persistent();
        if lighting != old.lighting.persistent()
            || self.library != old.library
            || !app.join("profile.json").exists()
        {
            Self {
                lighting,
                library: self.library.clone(),
            }
            .save_to(app)?;
        }
        let s = self.lighting;
        let state = Runtime {
            inode: inode(app)?,
            state: s.state,
            active_power: s.active_power,
            interrupted_rgb: s.interrupted_rgb,
        };
        let dir = path.parent().unwrap();
        fs::create_dir_all(dir)?;
        let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
        tmp.write_all(&serde_json::to_vec(&state)?)?;
        tmp.persist(path)?;
        Ok(())
    }
    fn load_from(dir: &Path) -> Result<Self, Failure> {
        // A broken profile may have been switched off. Never overwrite it
        // with the default enabled settings during an automatic update.
        match fs::read(dir.join("acer-kbd/profile.json")) {
            Ok(data) => {
                let mut doc = serde_json::from_slice::<Self>(&data)
                    .ok()
                    .filter(|s| s.valid())
                    .ok_or(Failure::InvalidProfile)?;
                let app = dir.join("acer-kbd");
                if let Some(path) = runtime_path(&app) {
                    doc.lighting = doc.lighting.persistent();
                    if let Ok(data) = fs::read(path)
                        && let Ok(rt) = serde_json::from_slice::<Runtime>(&data)
                        && rt.state.idle <= 2
                        && Some(rt.inode) == inode(&app).ok()
                    {
                        doc.lighting.state = rt.state;
                        doc.lighting.active_power = rt.active_power;
                        doc.lighting.interrupted_rgb = rt.interrupted_rgb;
                    }
                }
                Ok(doc)
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                Ok(fs::read_to_string(dir.join("AcerKbd/acer-kbd.conf"))
                    .ok()
                    .and_then(|data| legacy_profile(&data))
                    .map(|profile| Settings {
                        profile,
                        mode: Mode::Manual,
                        ..Settings::default()
                    })
                    .map(|lighting| Self {
                        lighting,
                        ..Self::default()
                    })
                    .unwrap_or_default())
            }
            Err(_) => Err(Failure::IoError),
        }
    }
}

impl Settings {
    pub fn preview(self, mode: Mode) -> Self {
        self.with_mode(mode, palette::current_dir().as_deref())
    }

    fn with_mode(mut self, mode: Mode, current: Option<&Path>) -> Self {
        if self.mode == Mode::Manual {
            self.manual_color = Some(self.profile.color);
        }
        self.mode = mode;
        if mode == Mode::Manual {
            self.profile.color = self.manual_color.take().unwrap_or(self.profile.color);
            self.source = Some(Mode::Manual);
        } else if mode == Mode::Wallpaper
            && let Some(color) = self.state.pinned
        {
            self.profile.color = color;
            self.source = Some(mode);
        } else if let Some((source, color)) =
            current.and_then(|dir| palette::automatic(dir, mode, self.wallpaper))
        {
            self.profile.color = color;
            self.source = Some(source);
        } else {
            // A missing theme must never make the keyboard go black.
            self.source = None;
        }
        self
    }
}

impl Document {
    fn save_to(&self, app_dir: &Path) -> io::Result<()> {
        let mut temp = tempfile::NamedTempFile::new_in(app_dir)?;
        let mut data = serde_json::to_vec(self)?;
        data.push(b'\n');
        temp.write_all(&data)?;
        temp.as_file().sync_all()?;
        temp.persist(app_dir.join("profile.json"))?;
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Replace(Settings),
    Configure(Change),
    Preview,
    TestWhite,
    TestPower,
    PowerEvent,
    Session {
        idle: u8,
        locked: bool,
        sleeping: bool,
        resume: bool,
    },
    Restore,
    Sync,
    ChooseMode(Mode),
    Power(bool),
    Set(Profile),
    ChooseColor(Color),
    ChooseBrightness(Level),
}

impl Action {
    fn update(self, mut settings: Settings, current: Option<&Path>) -> Settings {
        match self {
            Self::Replace(mut next) => {
                next.interrupted_rgb = settings.interrupted_rgb;
                settings = next.with_mode(next.mode, current);
            }
            Self::Configure(change) => {
                change.update(&mut settings);
                if matches!(change, Change::Algorithm(_)) && settings.mode == Mode::Wallpaper {
                    settings = settings.with_mode(Mode::Wallpaper, current);
                }
            }
            Self::Preview
            | Self::TestPower
            | Self::TestWhite
            | Self::PowerEvent
            | Self::Session { .. } => {}
            Self::Sync if settings.mode == Mode::Manual => {}
            Self::Sync | Self::ChooseMode(_) => {
                let mode = match self {
                    Self::ChooseMode(mode) => mode,
                    _ => settings.mode,
                };
                settings = settings.with_mode(mode, current);
            }
            Self::Restore | Self::Power(_) => {
                if let Self::Power(enabled) = self {
                    settings.enabled = enabled;
                }
                if settings.mode != Mode::Manual && (settings.enabled || self == Self::Restore) {
                    settings = settings.with_mode(settings.mode, current);
                }
            }
            Self::Set(profile) => {
                settings = Settings {
                    profile,
                    enabled: true,
                    mode: Mode::Manual,
                    manual_color: None,
                    source: Some(Mode::Manual),
                    ..settings
                };
            }
            Self::ChooseColor(color) => {
                if settings.mode != Mode::Manual {
                    return settings;
                }
                settings.profile.color = color;
                settings.mode = Mode::Manual;
                settings.manual_color = None;
                settings.source = Some(Mode::Manual);
            }
            Self::ChooseBrightness(brightness) => {
                settings.profile.brightness = brightness;
            }
        };
        settings
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Applied {
    pub monitor_changed: bool,
    pub library: policy::Library,
    pub settings: Settings,
    pub reply: Option<Reply>,
    pub save_failed: bool,
}

fn lock_settings(app_dir: &Path) -> Result<File, Failure> {
    lock_file(&app_dir.join("profile.lock"))
}

fn lock_file(path: &Path) -> Result<File, Failure> {
    let lock = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
        .map_err(|_| Failure::IoError)?;
    if !lock.metadata().map_err(|_| Failure::IoError)?.is_file() {
        return Err(Failure::UnsafeLock);
    }
    let start = Instant::now();
    loop {
        match lock.try_lock() {
            Ok(()) => return Ok(lock),
            Err(TryLockError::WouldBlock) if start.elapsed() < Duration::from_secs(9) => {
                thread::sleep(Duration::from_millis(20));
            }
            Err(TryLockError::WouldBlock) => return Err(Failure::ControllerBusy),
            Err(TryLockError::Error(_)) => return Err(Failure::IoError),
        }
    }
}

// Touch the existing lock without taking it. A transition owner checks the
// timestamp while waiting for the helper and closes its control pipe on change.
pub fn cancel_transition() {
    if let Some(dir) = config_dir()
        && let Ok(file) = OpenOptions::new()
            .write(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(dir.join("acer-kbd/profile.lock"))
        && matches!(file.try_lock(), Err(TryLockError::WouldBlock))
    {
        let _ = file.set_modified(std::time::SystemTime::now());
    }
}

fn resolve_output(
    previous: Settings,
    settings: &mut Settings,
    action: Action,
    supply: Option<Supply>,
) -> Result<Option<Request>, Failure> {
    if !settings.valid() {
        return Err(Failure::InvalidInput);
    }
    let rule_changed = settings.power.low.threshold != previous.power.low.threshold
        || settings.power.critical.threshold != previous.power.critical.threshold
        || settings.power.low.enabled != previous.power.low.enabled
        || settings.power.critical.enabled != previous.power.critical.enabled;
    let tier = if rule_changed && supply.is_some() {
        Tier::Manual
    } else {
        previous.active_power
    };
    settings.active_power = settings.power.select(supply, tier);
    let last = settings
        .interrupted_rgb
        .take()
        .or_else(|| previous.effective().map(Profile::output));
    let force = matches!(action, Action::Restore | Action::Power(_))
        || matches!(action, Action::Session { resume: true, .. }) && settings.enabled
        || (previous.state.sleeping && !settings.state.sleeping && settings.effective().is_some());
    let mut edge = settings.transition;
    if matches!(action, Action::Session { sleeping: true, .. }) {
        edge.duration_ms = edge.duration_ms.min(400);
    }
    let Some(to) = settings.effective() else {
        if let Some(from) = last
            && from != Color::DARK
            && edge.enabled
            && edge.fade_out
        {
            if !edge.shared {
                edge.duration_ms = edge.out_ms;
            }
            if settings.state.sleeping {
                edge.duration_ms = edge.duration_ms.min(400);
            }
            return Ok(Some(Request::FadeOff {
                from,
                transition: edge,
            }));
        }
        return Ok((force || last.is_some()).then_some(Request::Off));
    };
    let Some(from) =
        last.filter(|_| !force || previous.interrupted_rgb.is_some() && action != Action::Restore)
    else {
        if edge.enabled && edge.fade_in {
            if !edge.shared {
                edge.duration_ms = edge.in_ms;
            }
            let special = match action {
                Action::Restore => settings.automation.login_ms,
                Action::Session { resume: true, .. } => settings.automation.wake_ms,
                _ => 0,
            };
            if special != 0 {
                edge.duration_ms = special;
            }
            return Ok(Some(Request::Fade {
                from: Color::DARK,
                to,
                transition: edge,
                preview: false,
            }));
        }
        return Ok(Some(Request::Enable(to)));
    };
    let preview = action == Action::Preview;
    if preview
        || (settings.transition.enabled
            && from != to.output()
            && !matches!(action, Action::ChooseBrightness(_)))
    {
        return Ok(Some(Request::Fade {
            from,
            to,
            transition: edge,
            preview,
        }));
    }
    Ok((from != to.output() || matches!(action, Action::Set(_))).then_some(Request::Set(to)))
}

fn apply_in(
    dir: &Path,
    action: Action,
    hardware: impl FnMut(Request) -> Result<Reply, Failure>,
) -> Result<Applied, Failure> {
    apply_document(dir, action, None, None, hardware)
}

fn apply_document(
    dir: &Path,
    mut action: Action,
    edit: Option<Edit>,
    replacement: Option<Document>,
    mut hardware: impl FnMut(Request) -> Result<Reply, Failure>,
) -> Result<Applied, Failure> {
    let app_dir = dir.join("acer-kbd");
    fs::create_dir_all(&app_dir).map_err(|_| Failure::IoError)?;
    // Do not let login restoration overwrite a more recent toggle from the UI.
    let _guard = lock_settings(&app_dir)?;
    let original = Document::load_from(dir)?;
    if (replacement.is_some() || matches!(edit, Some(Edit::Import { .. })))
        && app_dir.join("profile.json").is_file()
    {
        preferences::Backup::snapshot(&app_dir, &original)?;
    }
    let previous = original.lighting;
    let mut document = replacement.unwrap_or_else(|| original.clone());
    if let Action::Replace(next) = action {
        document.lighting = next;
        document.lighting.enabled &= previous.enabled;
        document.lighting.interrupted_rgb = previous.interrupted_rgb;
        document.lighting.state = previous.state;
    }
    let current = palette::current_dir();
    let current = current.as_deref();
    let snapshot = (action == Action::Sync && edit.is_none())
        .then(|| palette::signature(current))
        .flatten();
    let changed = document.select_theme(current);
    if !changed
        && matches!(
            edit,
            Some(
                Edit::Save { .. }
                    | Edit::Rename { .. }
                    | Edit::Delete { .. }
                    | Edit::Duplicate { .. }
                    | Edit::Import { .. }
                    | Edit::Correction { .. }
                    | Edit::Automation { .. }
                    | Edit::Effect { .. }
            )
        )
    {
        action = Action::PowerEvent;
    }
    if let Some(edit) = edit {
        document.edit(edit, current)?;
    }
    if let Action::Session {
        idle,
        locked,
        sleeping,
        ..
    } = action
    {
        if idle > 2 {
            return Err(Failure::InvalidInput);
        }
        let state = &mut document.lighting.state;
        state.idle = idle;
        state.locked = locked;
        state.sleeping = sleeping;
        state.effect_paused = document.lighting.effect.enabled && (idle != 0 || locked || sleeping);
    }
    if matches!(action, Action::ChooseColor(_)) && document.lighting.mode != Mode::Manual {
        return Err(Failure::InvalidInput);
    }
    let mode = match action {
        Action::ChooseMode(m) => m,
        Action::Set(_) => Mode::Manual,
        _ => document.lighting.mode,
    };
    document.prepare(current, mode);
    if changed
        && !matches!(
            action,
            Action::ChooseMode(_) | Action::Restore | Action::Sync | Action::Set(_)
        )
    {
        document.lighting = Action::Sync.update(document.lighting, current);
    }
    if matches!(action, Action::Replace(_)) {
        action = Action::Replace(document.lighting);
    }
    let mut settings = action.update(document.lighting, current);
    if let Some(key) = document.library.bound.as_ref() {
        document.library.themes.insert(key.clone(), settings.into());
    }
    if action == Action::Sync
        && let Some(before) = snapshot
        && Some(before) != palette::signature(current)
    {
        return Ok(Applied {
            monitor_changed: false,
            library: original.library,
            settings: previous,
            reply: None,
            save_failed: false,
        });
    }
    let output_action =
        if matches!(action, Action::Set(_)) && !app_dir.join("profile.json").is_file() {
            Action::Power(true)
        } else {
            action
        };
    let supply = (settings.power.enabled || settings.effect.enabled)
        .then(Supply::read)
        .flatten();
    let mut request = resolve_output(previous, &mut settings, output_action, supply)?;
    let mut previous = previous;
    let mut handoff = None;
    let mut missing_owner = false;
    if previous.effect.enabled || settings.effect.enabled {
        let next = if previous.subscriptions() == settings.subscriptions() {
            settings.program(supply)
        } else {
            // The replacement service will evaluate fresh Wayland/session state.
            None
        };
        let force = request.is_some() || matches!(action, Action::TestPower | Action::TestWhite);
        let needs_owner = next.is_some();
        handoff = match effects::handoff(&app_dir, next, force) {
            // A failed IPC exchange must not veto an Off. The hardware
            // helper revokes any surviving writer under the keyboard lock.
            Err(_) if matches!(request, Some(Request::Off | Request::FadeOff { .. })) => {
                request = Some(Request::Off);
                None
            }
            other => other?,
        };
        missing_owner = needs_owner && handoff.is_none();
        if let Some(frame) = handoff.as_ref().and_then(|h| h.frame) {
            previous.interrupted_rgb = Some(frame);
            settings.interrupted_rgb = Some(frame);
            request = resolve_output(previous, &mut settings, output_action, supply)?;
        }
    }
    if action == Action::TestPower {
        settings.effective().ok_or(Failure::InvalidInput)?;
        let mut dark = settings;
        dark.enabled = false;
        let off = resolve_output(previous, &mut dark, Action::Power(false), supply)?
            .ok_or(Failure::InvalidInput)?;
        let result = hardware(off)?;
        if let Some(frame) = result.interrupted_rgb {
            document.lighting.interrupted_rgb = Some(frame);
            let save_failed = document.commit(&original, &app_dir).is_err();
            return Ok(Applied {
                monitor_changed: false,
                library: document.library,
                settings: document.lighting,
                reply: Some(result),
                save_failed,
            });
        }
        request = resolve_output(dark, &mut settings, Action::Power(true), supply)?;
    }
    if action == Action::TestWhite {
        let restore = settings.effective().ok_or(Failure::InvalidInput)?;
        let white = Color([255; 3]);
        let target = Profile {
            color: settings.correction.apply(white, false, false),
            ..restore
        };
        let result = send(Request::Set(target));
        if result.is_ok() {
            thread::sleep(Duration::from_millis(1200));
        }
        let reply = hardware(Request::Set(restore))?;
        result?;
        if let Some(h) = handoff {
            h.commit()?;
        }
        return Ok(Applied {
            monitor_changed: false,
            library: original.library,
            settings: original.lighting,
            reply: Some(reply),
            save_failed: false,
        });
    }
    let mut reply = request.map(&mut hardware).transpose()?;
    if action == Action::Power(false) && reply.is_some_and(|r| r.interrupted_rgb.is_some()) {
        // A session event may have interrupted a manual fade-out. It must
        // never leave the LEDs lit while the saved state says Off.
        reply = Some(hardware(Request::Off)?);
    }
    settings.interrupted_rgb = reply.and_then(|r| r.interrupted_rgb);
    document.lighting = settings;
    let save_failed = (document != original || action == Action::Restore)
        && document.commit(&original, &app_dir).is_err();
    if !save_failed
        && settings.interrupted_rgb.is_none()
        && let Some(h) = handoff
    {
        h.commit()?;
    }
    Ok(Applied {
        monitor_changed: missing_owner
            || previous.subscriptions() != settings.subscriptions()
            || original.library.periods != document.library.periods,
        library: document.library,
        settings,
        reply,
        save_failed,
    })
}

pub fn snapshot_on_upgrade() -> Result<(), Failure> {
    let dir = config_dir().ok_or(Failure::IoError)?;
    let app = dir.join("acer-kbd");
    let marker = app.join("backups/version");
    let version = env!("CARGO_PKG_VERSION");
    if !has_profile() || fs::read_to_string(&marker).as_deref().ok() == Some(version) {
        return Ok(());
    }
    let _guard = lock_settings(&app)?;
    if fs::read_to_string(&marker).as_deref().ok() != Some(version) {
        preferences::Backup::snapshot(&app, &Document::load_from(&dir)?)?;
        let mut tmp =
            tempfile::NamedTempFile::new_in(app.join("backups")).map_err(|_| Failure::IoError)?;
        tmp.write_all(version.as_bytes())
            .map_err(|_| Failure::IoError)?;
        tmp.persist(marker).map_err(|_| Failure::IoError)?;
    }
    Ok(())
}

pub fn recover() -> Result<Applied, Failure> {
    let dir = config_dir().ok_or(Failure::IoError)?;
    let app = dir.join("acer-kbd");
    let data = preferences::Backup::latest()?;
    {
        let _guard = lock_settings(&app)?;
        if !matches!(Document::load_from(&dir), Err(Failure::InvalidProfile)) {
            return Err(Failure::InvalidInput);
        }
        let path = app.join("profile.json");
        let mut copy = tempfile::Builder::new()
            .prefix("damaged-")
            .suffix(".json")
            .tempfile_in(&app)
            .map_err(|_| Failure::IoError)?;
        std::io::copy(
            &mut File::open(path).map_err(|_| Failure::IoError)?,
            &mut copy,
        )
        .map_err(|_| Failure::IoError)?;
        copy.as_file().sync_all().map_err(|_| Failure::IoError)?;
        copy.keep().map_err(|_| Failure::IoError)?;
        let mut doc = Document {
            lighting: data.lighting,
            library: data.library,
        };
        doc.lighting.enabled = false;
        doc.save_to(&app).map_err(|_| Failure::SaveFailed)?;
    }
    let mut result = apply(Action::Power(false))?;
    result.monitor_changed = true;
    Ok(result)
}

pub fn revise(edit: Option<Edit>, replacement: Option<Document>) -> Result<Applied, Failure> {
    let dir = config_dir().ok_or(Failure::IoError)?;
    if replacement.as_ref().is_some_and(|d| !d.valid()) {
        return Err(Failure::InvalidProfile);
    }
    cancel_transition();
    let action = replacement
        .as_ref()
        .map_or(Action::Sync, |d| Action::Replace(d.lighting));
    let stamp = || {
        dir.join("acer-kbd/profile.lock")
            .metadata()
            .ok()?
            .modified()
            .ok()
    };
    let start = stamp();
    apply_document(&dir, action, edit, replacement, |r| {
        send_checked(r, false, || start.is_some() && start != stamp())
    })
}

pub fn apply(action: Action) -> Result<Applied, Failure> {
    let dir = config_dir().ok_or(Failure::IoError)?;
    if !matches!(action, Action::PowerEvent | Action::Sync | Action::Restore) {
        cancel_transition();
    }
    let stamp = || {
        let lock = dir
            .join("acer-kbd/profile.lock")
            .metadata()
            .ok()?
            .modified()
            .ok()?;
        let theme = if action == Action::Sync {
            palette::signature(palette::current_dir().as_deref())
        } else {
            None
        };
        Some((lock, theme))
    };
    let start = stamp();
    apply_in(&dir, action, |request| {
        let start = start.or_else(stamp);
        send_checked(request, action == Action::Sync, || stamp() != start)
    })
}

pub fn sync(settle: bool) -> Result<Settings, Failure> {
    // A second wallpaper can arrive while ffmpeg or the controller is busy.
    // systemd coalesces events during the oneshot, so recheck before exiting.
    let modified = || palette::signature(palette::current_dir().as_deref());
    for _ in 0..12 {
        let before = modified();
        if settle {
            std::thread::sleep(std::time::Duration::from_millis(280));
            if before != modified() {
                continue;
            }
        }
        let result = apply(Action::Sync)?;
        if result.save_failed {
            return Err(Failure::SaveFailed);
        }
        if before == modified() {
            return Ok(result.settings);
        }
    }
    Err(Failure::ControllerBusy)
}

pub fn restore_at_login() -> Result<Applied, Failure> {
    let delays = [250, 500, 1000, 2000];
    for delay in delays {
        match apply(Action::Restore) {
            Err(
                Failure::ControllerBusy
                | Failure::FirmwareError
                | Failure::BrightnessMismatch
                | Failure::MissingDriver
                | Failure::Unavailable
                | Failure::Timeout,
            ) => {
                thread::sleep(Duration::from_millis(delay));
            }
            result => return result,
        }
    }
    apply(Action::Restore)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request {
    FadeOff {
        from: Color,
        transition: Transition,
    },
    Fade {
        from: Color,
        to: Profile,
        transition: Transition,
        preview: bool,
    },
    Status,
    Off,
    Set(Profile),
    Enable(Profile),
}

impl Request {
    pub fn helper_args(self) -> Vec<String> {
        match self {
            Self::FadeOff { from, transition } => vec![
                "fade-off".into(),
                from.to_string(),
                transition.duration_ms.to_string(),
                transition.easing.name().into(),
            ],
            Self::Fade {
                from,
                to,
                transition,
                preview,
            } => vec![
                if preview { "preview" } else { "fade" }.into(),
                from.to_string(),
                to.color.to_string(),
                to.brightness.get().to_string(),
                transition.duration_ms.to_string(),
                transition.easing.name().into(),
            ],
            Self::Status => vec!["status".into()],
            Self::Off => vec!["off".into()],
            Self::Set(profile) | Self::Enable(profile) => vec![
                if matches!(self, Self::Enable(_)) {
                    "enable"
                } else {
                    "set"
                }
                .into(),
                profile.color.to_string().trim_start_matches('#').into(),
                profile.brightness.get().to_string(),
            ],
        }
    }

    /// Parse the restricted helper interface without forwarding any raw firmware input.
    pub fn parse_helper(args: &[String]) -> Result<Self, Failure> {
        match args
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>()
            .as_slice()
        {
            ["status"] => Ok(Self::Status),
            ["off"] => Ok(Self::Off),
            ["fade-off", from, ms, curve] => {
                let transition = Transition {
                    duration_ms: ms.parse().map_err(|_| Failure::InvalidInput)?,
                    easing: transition::Easing::parse(curve)?,
                    ..Default::default()
                };
                if !transition.valid() {
                    return Err(Failure::InvalidInput);
                }
                Ok(Self::FadeOff {
                    from: Color::parse(from)?,
                    transition,
                })
            }
            [
                command @ ("fade" | "preview"),
                from,
                color,
                level,
                ms,
                curve,
            ] => {
                let transition = Transition {
                    enabled: true,
                    duration_ms: ms.parse().map_err(|_| Failure::InvalidInput)?,
                    easing: transition::Easing::parse(curve)?,
                    ..Default::default()
                };
                if !transition.valid() {
                    return Err(Failure::InvalidInput);
                }
                Ok(Self::Fade {
                    from: Color::frame(from)?,
                    to: Profile {
                        color: Color::parse(color)?,
                        brightness: Level::parse(level)?,
                    },
                    transition,
                    preview: *command == "preview",
                })
            }
            [command @ ("set" | "enable"), color, level] => {
                let profile = Profile {
                    color: Color::parse(color)?,
                    brightness: Level::parse(level)?,
                };
                Ok(if *command == "enable" {
                    Self::Enable(profile)
                } else {
                    Self::Set(profile)
                })
            }
            _ => Err(Failure::InvalidInput),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct Reply {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[serde(deserialize_with = "frame")]
    pub interrupted_rgb: Option<Color>,
    pub enabled: bool,
    pub firmware_level: u8,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub requested_brightness: Option<Level>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Failure {
    InvalidInput,
    InvalidProfile,
    Black,
    PermissionDenied,
    UnsupportedMachine,
    UnsupportedFirmware,
    MissingDriver,
    UnsafeLock,
    ControllerBusy,
    FirmwareError,
    BrightnessMismatch,
    IoError,
    Timeout,
    Unavailable,
    SaveFailed,
    MonitorUnavailable,
}

impl Failure {
    pub fn code(self) -> &'static str {
        match self {
            Self::InvalidInput => "invalid-input",
            Self::InvalidProfile => "invalid-profile",
            Self::Black => "black",
            Self::PermissionDenied => "permission-denied",
            Self::UnsupportedMachine => "unsupported-machine",
            Self::UnsupportedFirmware => "unsupported-firmware",
            Self::MissingDriver => "missing-driver",
            Self::UnsafeLock => "unsafe-lock",
            Self::ControllerBusy => "controller-busy",
            Self::FirmwareError => "firmware-error",
            Self::BrightnessMismatch => "brightness-mismatch",
            Self::IoError => "io-error",
            Self::Timeout => "timeout",
            Self::Unavailable => "unavailable",
            Self::SaveFailed => "save-failed",
            Self::MonitorUnavailable => "monitor-unavailable",
        }
    }
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

pub fn wait_bounded(child: &mut Child, timeout: Duration) -> Result<ExitStatus, Failure> {
    match wait::until(child, timeout, None, || false, 0) {
        Ok(Some(status)) => Ok(status),
        result => {
            // A privileged child may not be killable by the caller.
            if child.kill().is_ok() {
                let _ = child.wait();
            }
            Err(if result.is_err() {
                Failure::IoError
            } else {
                Failure::Timeout
            })
        }
    }
}

pub fn send(request: Request) -> Result<Reply, Failure> {
    send_checked(request, false, || false)
}

fn send_checked(
    request: Request,
    theme: bool,
    cancelled: impl Fn() -> bool,
) -> Result<Reply, Failure> {
    #[derive(Deserialize)]
    struct Rejected {
        error: Failure,
    }

    let mut child = Command::new("/usr/bin/pkexec")
        .args([
            OsStr::new("--disable-internal-agent"),
            OsStr::new("/usr/lib/acer-kbd/acer-kbd-hw"),
        ])
        .args(request.helper_args())
        .stdin(
            if matches!(request, Request::Fade { .. } | Request::FadeOff { .. }) {
                Stdio::piped()
            } else {
                Stdio::null()
            },
        )
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| Failure::Unavailable)?;
    let status =
        if let Request::Fade { transition, .. } | Request::FadeOff { transition, .. } = request {
            let duration = u64::from(transition.duration_ms)
                * if matches!(request, Request::Fade { preview: true, .. }) {
                    2
                } else {
                    1
                };
            let changes = config_dir().and_then(|dir| {
                let watch = wait::Changes::new(&dir.join("acer-kbd/profile.lock"))?;
                if theme {
                    let current = palette::current_dir()?;
                    watch.add(&current)?;
                    watch.add(&current.join("theme"))?;
                    for file in ["background", "theme/colors.toml", "theme/keyboard.rgb"] {
                        let path = current.join(file);
                        if path.is_file() {
                            watch.add(&path)?;
                        }
                    }
                }
                Some(watch)
            });
            match wait::until(
                &mut child,
                Duration::from_millis(duration + 4000),
                changes,
                cancelled,
                35,
            ) {
                Ok(Some(status)) => status,
                _ => {
                    drop(child.stdin.take());
                    wait_bounded(&mut child, Duration::from_secs(2))?
                }
            }
        } else {
            wait_bounded(&mut child, Duration::from_secs(5))?
        };
    let output = child.wait_with_output().map_err(|_| Failure::IoError)?;
    if !status.success() {
        return Err(serde_json::from_slice::<Rejected>(&output.stdout)
            .map(|reply| reply.error)
            .unwrap_or(Failure::Unavailable));
    }
    let reply: Reply =
        serde_json::from_slice(&output.stdout).map_err(|_| Failure::FirmwareError)?;
    if reply.enabled != (reply.firmware_level > 0)
        || reply.firmware_level > 2
        || match request {
            Request::Set(profile)
            | Request::Enable(profile)
            | Request::Fade { to: profile, .. } => {
                reply.firmware_level != 2 || reply.requested_brightness != Some(profile.brightness)
            }
            Request::FadeOff { .. } => {
                reply.enabled != reply.interrupted_rgb.is_some()
                    || reply.requested_brightness.is_some()
            }
            Request::Off => reply.enabled || reply.requested_brightness.is_some(),
            Request::Status => reply.requested_brightness.is_some(),
        }
    {
        return Err(Failure::FirmwareError);
    }
    Ok(reply)
}

#[cfg(test)]
mod tests {
    use super::*;

    impl Action {
        fn resolve(
            self,
            previous: Settings,
            current: Option<&Path>,
        ) -> (Settings, Option<Request>) {
            let mut s = self.update(previous, current);
            let request = resolve_output(previous, &mut s, self, None).unwrap();
            (s, request)
        }
    }

    #[test]
    fn stale_manual_edits_are_rejected_after_a_mode_switch() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("acer-kbd");
        fs::create_dir(&root).unwrap();
        for mode in [Mode::Theme, Mode::Wallpaper] {
            let mut doc = Document::default();
            doc.lighting.mode = mode;
            doc.lighting.manual_color = Some(Color([42, 12, 16]));
            doc.save_to(&root).unwrap();
            let result = apply_in(dir.path(), Action::ChooseColor(Color::DEFAULT), |_| {
                panic!("unexpected write")
            });
            assert_eq!(result, Err(Failure::InvalidInput));
            assert_eq!(Document::load_from(dir.path()).unwrap(), doc);
        }
    }

    #[test]
    fn brightness_edits_do_not_restart_idle_deadlines() {
        let dir = tempfile::tempdir().unwrap();
        let mut rules = policy::Automation {
            idle: true,
            ..Default::default()
        };
        let edit = |value| {
            apply_document(
                dir.path(),
                Action::Sync,
                Some(Edit::Automation { value }),
                None,
                |_| panic!("changing idle rules while active must not write RGB"),
            )
            .unwrap()
            .monitor_changed
        };
        assert!(edit(rules));
        rules.dim_level = Level(10);
        assert!(!edit(rules));
        rules.off_after += 1;
        assert!(edit(rules));
        rules.lock = true;
        assert!(edit(rules));
        rules.display = true;
        assert!(edit(rules));
    }

    #[test]
    fn session_off_is_reversible_and_never_undoes_manual_off() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("acer-kbd");
        fs::create_dir(&root).unwrap();
        let mut doc = Document::default();
        doc.lighting.automation.lock = true;
        doc.lighting.automation.idle = true;
        doc.lighting.automation.sleep = true;
        doc.lighting.profile.brightness = Level(30);
        doc.save_to(&root).unwrap();
        let update = |idle, locked, sleeping, expected| {
            let mut called = false;
            let action = Action::Session {
                idle,
                locked,
                sleeping,
                resume: false,
            };
            let result = apply_in(dir.path(), action, |r| {
                called = true;
                let brightness = match r {
                    Request::Off | Request::FadeOff { .. } => 0,
                    Request::Enable(p) | Request::Fade { to: p, .. } => p.brightness.get(),
                    _ => panic!("unexpected output"),
                };
                assert_eq!(Some(brightness), expected);
                Ok(Reply {
                    enabled: brightness > 0,
                    firmware_level: if brightness > 0 { 2 } else { 0 },
                    requested_brightness: Level::try_from(brightness).ok(),
                    interrupted_rgb: None,
                })
            })
            .unwrap();
            assert_eq!(called, expected.is_some());
            assert_eq!(result.settings.profile.brightness, Level(30));
        };
        update(1, false, false, Some(15));
        update(2, false, false, Some(0));
        update(0, true, false, None);
        update(0, true, true, None);
        update(0, true, false, None);
        update(0, false, false, Some(30));
        doc.lighting.enabled = false;
        doc.save_to(&root).unwrap();
        update(2, true, true, None);
        update(0, false, false, None);
    }

    #[test]
    fn power_edges_obey_durations_and_resume_from_acknowledged_frames() {
        let mut lit = Settings::default();
        lit.transition.shared = false;
        lit.transition.out_ms = 2400;
        lit.transition.in_ms = 650;
        let mut off = lit;
        off.state.sleeping = true;
        let request = resolve_output(lit, &mut off, Action::PowerEvent, None)
            .unwrap()
            .unwrap();
        assert!(matches!(
            request,
            Request::FadeOff {
                transition: Transition {
                    duration_ms: 400,
                    ..
                },
                ..
            }
        ));
        assert!(matches!(
            Request::parse_helper(&request.helper_args()),
            Ok(Request::FadeOff { .. })
        ));
        let mut wake = lit;
        let request = resolve_output(off, &mut wake, Action::PowerEvent, None)
            .unwrap()
            .unwrap();
        assert!(matches!(
            request,
            Request::Fade {
                from: Color::DARK,
                transition: Transition {
                    duration_ms: 650,
                    ..
                },
                ..
            }
        ));
        assert!(matches!(
            Request::parse_helper(&request.helper_args()),
            Ok(Request::Fade {
                from: Color::DARK,
                ..
            })
        ));
        let mut idle = lit;
        idle.state.idle = 2;
        let frame = Color([6, 3, 7]);
        idle.interrupted_rgb = Some(frame);
        wake.interrupted_rgb = Some(frame);
        assert!(
            matches!(resolve_output(idle,&mut wake,Action::PowerEvent,None),Ok(Some(Request::Fade{from,..})) if from==frame)
        );
        wake.transition.enabled = false;
        assert!(matches!(
            resolve_output(off, &mut wake, Action::PowerEvent, None),
            Ok(Some(Request::Enable(_)))
        ));
    }

    #[test]
    fn zero_is_only_valid_as_a_hardware_frame() {
        assert_eq!(Color::parse("#000000"), Err(Failure::Black));
        let reply = Reply {
            enabled: true,
            firmware_level: 2,
            requested_brightness: None,
            interrupted_rgb: Some(Color::DARK),
        };
        assert_eq!(
            serde_json::from_slice::<Reply>(&serde_json::to_vec(&reply).unwrap()).unwrap(),
            reply
        );
        for curve in [
            transition::Easing::Linear,
            transition::Easing::EaseInOut,
            transition::Easing::EaseOut,
        ] {
            let minimum = Color([1, 0, 0]);
            assert_eq!(curve.interpolate(minimum, Color::DARK, 1.), Color::DARK);
            assert_eq!(curve.interpolate(Color::DARK, minimum, 1.), minimum);
        }
    }

    #[test]
    fn options_and_hardware_requests_are_bounded() {
        for args in [
            &["transition", "duration", "299"][..],
            &["transition", "duration", "3001"],
            &["power", "low", "10", "40"],
            &["power", "critical", "50", "off"],
        ] {
            let s = Settings::default();
            let action = Action::Configure(Change::parse(args).unwrap());
            let mut next = action.update(s, None);
            assert_eq!(
                resolve_output(s, &mut next, action, None),
                Err(Failure::InvalidInput)
            );
        }
        for ms in [300, 3000] {
            let request = Request::Fade {
                from: Color::DEFAULT,
                to: Profile::default(),
                transition: Transition {
                    duration_ms: ms,
                    ..Transition::default()
                },
                preview: false,
            };
            let mut args = request.helper_args();
            assert_eq!(Request::parse_helper(&args), Ok(request));
            args[4] = "3001".into();
            assert_eq!(Request::parse_helper(&args), Err(Failure::InvalidInput));
        }
    }

    #[test]
    fn automatic_off_and_resume_preserve_manual_intent() {
        let mut previous = Settings::default();
        previous.power.enabled = true;
        previous.active_power = Tier::Ac;
        let mut next = previous;
        let ac = Some(Supply {
            ac: true,
            percent: 10,
        });
        let battery = Some(Supply {
            ac: false,
            percent: 10,
        });
        assert_eq!(
            resolve_output(previous, &mut next, Action::PowerEvent, battery),
            Ok(Some(Request::FadeOff {
                from: previous.profile.output(),
                transition: previous.transition
            }))
        );
        assert!(next.enabled);
        assert_eq!(
            resolve_output(next, &mut next, Action::PowerEvent, battery),
            Ok(None)
        );
        let mut resumed = next;
        assert_eq!(
            resolve_output(next, &mut resumed, Action::PowerEvent, ac),
            Ok(Some(Request::Fade {
                from: Color::DARK,
                to: previous.profile,
                transition: Transition::default(),
                preview: false
            }))
        );
        next.enabled = false;
        assert_eq!(
            resolve_output(next, &mut next, Action::PowerEvent, ac),
            Ok(None)
        );
    }

    #[test]
    fn new_target_starts_at_last_frame_without_rescaling_it() {
        let mut previous = Settings::default();
        previous.profile.brightness = Level(40);
        previous.mode = Mode::Manual;
        let from = Color([20, 30, 40]);
        previous.interrupted_rgb = Some(from);
        let (next, request) = Action::ChooseColor(Color([200, 40, 120])).resolve(previous, None);
        assert_eq!(next.interrupted_rgb, None);
        assert_eq!(
            request,
            Some(Request::Fade {
                from,
                to: next.profile,
                transition: previous.transition,
                preview: false
            })
        );
    }

    #[test]
    fn migrates_the_previous_apps_saved_color() {
        let saved = legacy_profile("[General]\ncolor=#abcdef\n").unwrap();
        assert_eq!(saved.color, Color::parse("#abcdef").unwrap());
        assert_eq!(saved.brightness, Level::FULL);
    }

    #[test]
    fn old_json_defaults_to_on_without_losing_color_or_brightness() {
        let settings: Settings =
            serde_json::from_str(r##"{"color":"#abcdef","brightness":42}"##).unwrap();
        assert!(settings.enabled);
        assert_eq!(settings.mode, Mode::Manual);
        assert_eq!(settings.profile.color, Color::parse("#abcdef").unwrap());
        assert_eq!(settings.profile.brightness, Level(42));
    }

    #[test]
    fn sync_respects_power_brightness_manual_color_and_duplicate_events() {
        let current = tempfile::tempdir().unwrap();
        let theme = current.path().join("theme");
        fs::create_dir(&theme).unwrap();
        fs::write(theme.join("keyboard.rgb"), "89b4fa").unwrap();
        let path = Some(current.path());
        let manual: Settings =
            serde_json::from_str(r##"{"color":"#7293ed","brightness":42,"enabled":false}"##)
                .unwrap();
        assert_eq!(Action::Sync.resolve(manual, path), (manual, None));
        let (auto, request) = Action::ChooseMode(Mode::Wallpaper).resolve(manual, path);
        assert_eq!(request, None);
        assert_eq!(auto.mode, Mode::Wallpaper);
        assert_eq!(auto.source, Some(Mode::Theme));
        assert_eq!(auto.profile.color, Color::parse("89b4fa").unwrap());
        assert_eq!(auto.manual_color, Some(manual.profile.color));
        let (lit, request) = Action::Power(true).resolve(auto, path);
        assert_eq!(
            request,
            Some(Request::Fade {
                from: Color::DARK,
                to: auto.profile,
                transition: Transition::default(),
                preview: false
            })
        );
        assert_eq!(Action::Sync.resolve(lit, path), (lit, None));
        fs::write(theme.join("keyboard.rgb"), "#123456").unwrap();
        let (updated, request) = Action::Sync.resolve(lit, path);
        assert_eq!(updated.profile.brightness, Level(42));
        assert_eq!(updated.profile.color, Color::parse("123456").unwrap());
        assert_eq!(
            request,
            Some(Request::Fade {
                from: lit.profile.output(),
                to: updated.profile,
                transition: lit.transition,
                preview: false
            })
        );
        let (back, request) = Action::ChooseMode(Mode::Manual).resolve(updated, path);
        assert_eq!(back.profile, manual.profile);
        assert_eq!(
            request,
            Some(Request::Fade {
                from: updated.profile.output(),
                to: manual.profile,
                transition: updated.transition,
                preview: false
            })
        );
        assert_eq!(Action::Sync.resolve(back, path), (back, None));
    }

    #[test]
    fn missing_sources_keep_last_color_until_an_available_theme_is_restored() {
        let dir = tempfile::tempdir().unwrap();
        let path = Some(dir.path());
        let settings = Settings::default();
        assert_eq!(Action::Sync.resolve(settings, path), (settings, None));
        fs::create_dir(dir.path().join("theme")).unwrap();
        fs::write(dir.path().join("theme/keyboard.rgb"), "#ca4f22").unwrap();
        let (restored, request) = Action::Restore.resolve(settings, path);
        assert_eq!(restored.profile.color, Color::parse("ca4f22").unwrap());
        assert_eq!(
            request,
            Some(Request::Fade {
                from: Color::DARK,
                to: restored.profile,
                transition: Transition::default(),
                preview: false
            })
        );
        let (missing, request) = Action::Sync.resolve(restored, None);
        assert_eq!(missing.profile, restored.profile);
        assert_eq!(missing.source, None);
        assert_eq!(request, None);
    }

    #[test]
    fn reload_restores_off_or_the_last_profile_and_preferences_edited_while_off() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path();
        let profile = Profile {
            color: Color::parse("#abcdef").unwrap(),
            brightness: Level(42),
        };
        let on = Reply {
            interrupted_rgb: None,
            enabled: true,
            firmware_level: 2,
            requested_brightness: Some(Level(42)),
        };
        let off = Reply {
            interrupted_rgb: None,
            enabled: false,
            firmware_level: 0,
            requested_brightness: None,
        };
        apply_in(path, Action::Set(profile), |request| {
            assert_eq!(
                request,
                Request::Fade {
                    from: Color::DARK,
                    to: profile,
                    transition: Transition::default(),
                    preview: false
                }
            );
            Ok(on)
        })
        .unwrap();
        apply_in(path, Action::Power(false), |request| {
            assert_eq!(
                request,
                Request::FadeOff {
                    from: profile.output(),
                    transition: Transition::default()
                }
            );
            Ok(off)
        })
        .unwrap();
        apply_in(path, Action::ChooseBrightness(Level(55)), |_| {
            panic!("output must stay off")
        })
        .unwrap();
        apply_in(path, Action::Restore, |request| {
            assert_eq!(request, Request::Off);
            Ok(off)
        })
        .unwrap();
        let changed = Profile {
            brightness: Level(55),
            ..profile
        };
        apply_in(path, Action::Power(true), |request| {
            assert_eq!(
                request,
                Request::Fade {
                    from: Color::DARK,
                    to: changed,
                    transition: Transition::default(),
                    preview: false
                }
            );
            Ok(Reply {
                requested_brightness: Some(Level(55)),
                ..on
            })
        })
        .unwrap();
        let restored = apply_in(path, Action::Restore, |request| {
            assert_eq!(
                request,
                Request::Fade {
                    from: Color::DARK,
                    to: changed,
                    transition: Transition::default(),
                    preview: false
                }
            );
            Ok(Reply {
                requested_brightness: Some(Level(55)),
                ..on
            })
        })
        .unwrap();
        assert_eq!(
            restored.settings,
            Settings {
                profile: changed,
                mode: Mode::Manual,
                source: Some(Mode::Manual),
                ..Settings::default()
            }
        );
    }

    #[test]
    fn automatic_updates_do_not_replace_invalid_profiles() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("acer-kbd");
        fs::create_dir(&path).unwrap();
        let file = path.join("profile.json");
        fs::write(&file, "{").unwrap();
        for action in [Action::Sync, Action::Restore] {
            assert_eq!(
                apply_in(root.path(), action, |_| panic!(
                    "unexpected hardware access"
                )),
                Err(Failure::InvalidProfile)
            );
        }
        assert_eq!(fs::read_to_string(file).unwrap(), "{");
    }

    #[test]
    fn interrupted_manual_off_finishes_before_a_session_event_can_run() {
        let dir = tempfile::tempdir().unwrap();
        let mut calls = Vec::new();
        let result = apply_in(dir.path(), Action::Power(false), |request| {
            calls.push(request);
            let fading = matches!(request, Request::FadeOff { .. });
            Ok(Reply {
                enabled: fading,
                firmware_level: if fading { 2 } else { 0 },
                requested_brightness: None,
                interrupted_rgb: fading.then_some(Color::DEFAULT),
            })
        })
        .unwrap();
        assert!(matches!(
            calls.as_slice(),
            [Request::FadeOff { .. }, Request::Off]
        ));
        assert!(!result.settings.enabled);
        assert!(!Document::load_from(dir.path()).unwrap().lighting.enabled);
    }

    #[test]
    fn firmware_errors_do_not_overwrite_the_desired_settings() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(
            apply_in(dir.path(), Action::Power(false), |_| Err(
                Failure::FirmwareError
            )),
            Err(Failure::FirmwareError)
        );
        assert!(!dir.path().join("acer-kbd/profile.json").exists());
    }

    #[test]
    fn scales_rgb_channels_at_distinct_levels() {
        let color = Color::parse("#ff8000").unwrap();
        assert_eq!(color.scaled(Level::FULL), [255, 128, 0]);
        assert_eq!(color.scaled(Level::parse("50").unwrap()), [128, 64, 0]);
        assert_eq!(color.scaled(Level::parse("15").unwrap()), [38, 19, 0]);
        assert_eq!(Color::parse("010000").unwrap().scaled(Level(1)), [1, 0, 0]);
    }

    #[test]
    fn rejects_black_invalid_rgb_and_out_of_range_levels() {
        for text in ["blue", "#1", "💡", "12345x", "123456\n"] {
            assert_eq!(Color::parse(text), Err(Failure::InvalidInput));
        }
        assert_eq!(Color::parse("#000000"), Err(Failure::Black));
        for text in ["", "0", "101", "-1", "+50", "50%", "50 "] {
            assert_eq!(Level::parse(text), Err(Failure::InvalidInput));
        }
    }

    #[test]
    fn profiles_round_trip_and_reject_bad_saved_values() {
        let profile = Profile {
            color: Color::parse("#1080d0").unwrap(),
            brightness: Level(15),
        };
        let encoded = serde_json::to_vec(&profile).unwrap();
        assert_eq!(
            serde_json::from_slice::<Profile>(&encoded).unwrap(),
            profile
        );
        assert!(
            serde_json::from_str::<Profile>(r##"{"color":"#1080d0","brightness":0}"##).is_err()
        );
    }
}

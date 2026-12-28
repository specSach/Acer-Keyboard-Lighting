#[cxx_qt::bridge]
pub mod ffi {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("acer-kbd/src/gui.h");
        fn run_gui(quick: bool) -> i32;
    }

    extern "Rust" {
        fn studio_colors(rgba: &[u8]) -> Vec<u32>;
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qproperty(QString, color)]
        #[qproperty(QString, mode)]
        #[qproperty(QString, source)]
        #[qproperty(i32, brightness)]
        #[qproperty(bool, power_details, cxx_name = "powerDetails")]
        #[qproperty(bool, available)]
        #[qproperty(bool, first_start, cxx_name = "firstStart")]
        #[qproperty(bool, enabled)]
        #[qproperty(bool, busy)]
        #[qproperty(bool, saving)]
        #[qproperty(QString, details)]
        #[qproperty(QString, preferences)]
        #[qproperty(QString, notice)]
        #[qproperty(QString, samples)]
        #[qproperty(QString, diagnostics)]
        #[qproperty(QString, performance)]
        #[qproperty(i32, elapsed)]
        #[qproperty(bool, analyzing)]
        #[qproperty(QString, status_code, cxx_name = "statusCode")]
        type Controller = super::Model;

        #[qinvokable]
        fn refresh(self: Pin<&mut Self>);
        #[qinvokable]
        fn reload(self: Pin<&mut Self>);
        #[qinvokable]
        fn configure(self: Pin<&mut Self>, command: &QString);
        #[qinvokable]
        fn revise(self: Pin<&mut Self>, command: &QString);
        #[qinvokable]
        fn diagnose(self: Pin<&mut Self>, clear: bool);
        #[qinvokable]
        fn measure(self: Pin<&mut Self>);
        #[qinvokable]
        fn customize(self: Pin<&mut Self>, json: &QString);
        #[qinvokable]
        fn transfer(self: Pin<&mut Self>, operation: &QString, path: &QString);
        #[qinvokable]
        fn analyze(self: Pin<&mut Self>, force: bool);
        #[qinvokable]
        #[cxx_name = "effectFrames"]
        fn effect_frames(
            self: &Self,
            settings: &QString,
            effect: &QString,
            colors: &QString,
        ) -> QString;
        #[qinvokable]
        #[cxx_name = "previewFrame"]
        fn preview_frame(self: &Self, index: i32) -> QString;
        #[qinvokable]
        #[cxx_name = "chooseMode"]
        fn choose_mode(self: Pin<&mut Self>, mode: &QString);
        #[qinvokable]
        #[cxx_name = "setPower"]
        fn set_power(self: Pin<&mut Self>, power: bool);
        #[qinvokable]
        #[cxx_name = "chooseColor"]
        fn choose_color(self: Pin<&mut Self>, color: &QString);
        #[qinvokable]
        #[cxx_name = "chooseBrightness"]
        fn choose_brightness(self: Pin<&mut Self>, level: i32);
    }

    impl cxx_qt::Threading for Controller {}
}

use crate::studio::studio_colors;
use acer_kbd_core::preferences::{Backup, Preferences, ProfileFile};
use acer_kbd_core::{Action, Applied, Color, Failure, Level, Mode, Settings};
use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::QString;
use std::pin::Pin;

pub struct Model {
    preview: std::cell::RefCell<Option<acer_kbd_core::effects::Program>>,
    color: QString,
    mode: QString,
    source: QString,
    brightness: i32,
    power_details: bool,
    available: bool,
    first_start: bool,
    enabled: bool,
    busy: bool,
    saving: bool,
    details: QString,
    preferences: QString,
    notice: QString,
    samples: QString,
    diagnostics: QString,
    performance: QString,
    elapsed: i32,
    analyzing: bool,
    pending: Option<Action>,
    analyze_again: bool,
    force_again: bool,
    status_code: QString,
}

impl Default for Model {
    fn default() -> Self {
        let saved = crate::Document::read();
        let available = saved.is_ok() && acer_kbd_core::has_profile();
        let doc = saved.unwrap_or_default();
        let settings = doc.lighting;
        let profile = settings.profile;
        let prefs = Preferences::load();
        Self {
            preview: Default::default(),
            notice: QString::from(if prefs.is_err() {
                "interface-error"
            } else {
                ""
            }),
            preferences: encode(&prefs.unwrap_or_default()),
            color: QString::from(profile.color.to_string().as_str()),
            mode: QString::from(settings.mode.name()),
            source: QString::from(settings.source.map_or("", Mode::name)),
            brightness: i32::from(profile.brightness.get()),
            power_details: false,
            available,
            first_start: !available
                && !acer_kbd_core::has_profile()
                && std::env::var_os("OMARCHY_LOOK_SCREENSHOT").is_none(),
            enabled: settings.enabled,
            busy: false,
            saving: false,
            details: QString::from(
                crate::info(settings, &doc.library, false)
                    .to_string()
                    .as_str(),
            ),
            samples: QString::from("{\"colors\":{}}"),
            diagnostics: QString::from("{}"),
            performance: QString::default(),
            elapsed: 0,
            analyzing: false,
            pending: None,
            analyze_again: false,
            force_again: false,
            status_code: QString::default(),
        }
    }
}

fn encode(prefs: &Preferences) -> QString {
    QString::from(serde_json::to_string(prefs).unwrap().as_str())
}

impl ffi::Controller {
    pub fn measure(mut self: Pin<&mut Self>) {
        if self.performance().to_string() == "running" {
            return;
        }
        self.as_mut().set_performance(QString::from("running"));
        let qt = self.qt_thread();
        std::thread::spawn(move || {
            let result = crate::measure_service()
                .map(|value| value.to_string())
                .unwrap_or_else(|_| "unavailable".into());
            let _ = qt.queue(move |obj| obj.set_performance(QString::from(result.as_str())));
        });
    }
    pub fn effect_frames(&self, settings: &QString, effect: &QString, colors: &QString) -> QString {
        let preview = || {
            let s: Settings = serde_json::from_str(&settings.to_string()).ok()?;
            let effect = serde_json::from_str(&effect.to_string()).ok()?;
            let wallpaper = serde_json::from_str(&colors.to_string()).ok()?;
            let p = s.effect_preview(effect, wallpaper)?;
            let result =
                serde_json::json!({"count":p.frame_count(),"first":p.frame(0),"colors":p.colors});
            self.rust().preview.replace(Some(p));
            Some(result.to_string())
        };
        QString::from(preview().as_deref().unwrap_or(r#"{"count":0,"colors":[]}"#))
    }
    pub fn preview_frame(&self, index: i32) -> QString {
        self.rust()
            .preview
            .borrow()
            .as_ref()
            .map(|p| QString::from(p.frame(index.max(0) as usize).to_string().as_str()))
            .unwrap_or_default()
    }
    pub fn diagnose(mut self: Pin<&mut Self>, clear: bool) {
        if *self.busy() || std::env::var_os("OMARCHY_LOOK_SCREENSHOT").is_some() {
            return;
        }
        self.as_mut().set_busy(true);
        let qt = self.qt_thread();
        std::thread::spawn(move || {
            use acer_kbd_core::{Request, palette, send};
            let cleared = !clear || palette::clear();
            use acer_kbd_cli::active;
            let status = send(Request::Status);
            let dmi = |field: &str| {
                std::fs::read_to_string(format!("/sys/class/dmi/id/{field}"))
                    .unwrap_or_default()
                    .trim()
                    .to_owned()
            };
            let report = serde_json::json!({"controller":status.as_ref().ok(),"error":status.err(),
                "model":dmi("product_name"),"board":dmi("board_name"),"bios":dmi("bios_version"),
                "panel":std::path::Path::new("/sys/class/backlight/intel_backlight/brightness").exists(),
                "driver":std::path::Path::new("/proc/acpi/call").exists(),
                "sync":active("acer-kbd-sync.path"),"monitor":active("acer-kbd-power.service"),
                "cache":palette::count(),"cleared":cleared})
            .to_string();
            let _ = qt.queue(move |mut obj| {
                obj.as_mut().set_diagnostics(QString::from(report.as_str()));
                obj.as_mut().set_busy(false);
                obj.as_mut().reload();
                let next = obj.as_mut().rust_mut().pending.take();
                if let Some(next) = next {
                    obj.run(next);
                }
            });
        });
    }

    pub fn revise(self: Pin<&mut Self>, command: &QString) {
        self.transfer(&QString::from("edit"), command);
    }
    pub fn customize(mut self: Pin<&mut Self>, json: &QString) {
        let Ok(next) = Preferences::parse(json.to_string().as_bytes()) else {
            self.as_mut().set_notice(QString::default());
            self.set_notice(QString::from("interface-error"));
            return;
        };
        let before =
            Preferences::parse(self.preferences().to_string().as_bytes()).unwrap_or_default();
        if before == next {
            return;
        }
        self.as_mut().set_preferences(encode(&next));
        if !*self.saving() && std::env::var_os("OMARCHY_LOOK_SCREENSHOT").is_none() {
            self.save_preferences(before, next);
        }
    }

    // At most one fsync in flight. UI changes are immediate; while saving,
    // the preferences property itself holds the newest pending snapshot.
    fn save_preferences(mut self: Pin<&mut Self>, before: Preferences, next: Preferences) {
        self.as_mut().set_saving(true);
        let qt = self.qt_thread();
        std::thread::spawn(move || {
            let result = Preferences::update(&before, &next);
            let fallback = result
                .is_err()
                .then(|| Preferences::load().unwrap_or(before));
            let _ = qt.queue(move |mut obj| {
                let pending = Preferences::parse(obj.preferences().to_string().as_bytes()).ok();
                if let Some(fallback) = fallback {
                    obj.as_mut().set_preferences(encode(&fallback));
                    obj.as_mut().set_notice(QString::default());
                    obj.as_mut().set_notice(QString::from("interface-error"));
                } else if let Some(latest) = pending
                    && latest != next
                {
                    obj.save_preferences(next, latest);
                    return;
                } else if let Ok(saved) = result {
                    obj.as_mut().set_preferences(encode(&saved));
                }
                obj.set_saving(false);
            });
        });
    }

    pub fn transfer(mut self: Pin<&mut Self>, operation: &QString, path: &QString) {
        if *self.busy() || std::env::var_os("OMARCHY_LOOK_SCREENSHOT").is_some() {
            return;
        }
        let payload = path.to_string();
        let operation = operation.to_string();
        let qt = self.qt_thread();
        self.as_mut().set_busy(true);
        self.as_mut().set_notice(QString::default());
        self.as_mut().set_status_code(QString::default());
        std::thread::spawn(move || {
            let result = (|| {
                let path = std::path::Path::new(&payload);
                if operation == "timer" {
                    crate::off_timer(payload.parse().map_err(|_| Failure::InvalidInput)?)?;
                    return Ok(None);
                }
                if let Some(name) = operation.strip_prefix("export-profile:") {
                    ProfileFile::export(path, name.to_owned())?;
                    return Ok(None);
                }
                let (document, prefs) = match operation.as_str() {
                    "undo" => {
                        let [before, after] =
                            serde_json::from_str(&payload).map_err(|_| Failure::InvalidProfile)?;
                        let applied =
                            crate::revise(Some(crate::Edit::Undo { before, after }), None)?;
                        return Ok(Some((applied, None)));
                    }
                    "recover" => {
                        let applied = acer_kbd_core::recover()?;
                        crate::monitor(applied.settings, true)?;
                        return Ok(Some((applied, None)));
                    }
                    "import-profile" => {
                        let applied = crate::revise(Some(ProfileFile::import(path)?), None)?;
                        return Ok(Some((applied, None)));
                    }
                    "edit" => {
                        let edit =
                            serde_json::from_str(&payload).map_err(|_| Failure::InvalidInput)?;
                        let applied = crate::revise(Some(edit), None)?;
                        return Ok(Some((applied, None)));
                    }
                    "export" => {
                        Backup::export(path, Preferences::load()?)?;
                        return Ok(None);
                    }
                    "import" | "previous" => {
                        let data = if operation == "previous" {
                            Backup::latest()?
                        } else {
                            Backup::import(path)?
                        };
                        (
                            crate::Document {
                                lighting: data.lighting,
                                library: data.library,
                            },
                            data.interface,
                        )
                    }
                    "reset" => (crate::Document::default(), Preferences::default()),
                    _ => return Err(Failure::InvalidInput),
                };
                let applied = crate::revise(None, Some(document))?;
                if applied.save_failed {
                    return Err(Failure::SaveFailed);
                }
                prefs.save().map_err(|_| Failure::SaveFailed)?;
                Ok(Some((applied, Some(prefs))))
            })();
            let _ = qt.queue(move |mut obj| {
                match result {
                    Ok(Some((applied, prefs))) => {
                        obj.as_mut().set_available(true);
                        obj.as_mut()
                            .show_settings(applied.settings, &applied.library);
                        if let Some(prefs) = prefs {
                            obj.as_mut().set_preferences(encode(&prefs));
                        }
                        obj.as_mut().set_notice(QString::from("loaded"));
                    }
                    Ok(None) => obj
                        .as_mut()
                        .set_notice(QString::from(if operation == "timer" {
                            "timer"
                        } else {
                            "exported"
                        })),
                    Err(Failure::InvalidInput) if operation == "edit" || operation == "undo" => {
                        obj.as_mut().set_notice(QString::from("edit-error"))
                    }
                    Err(Failure::InvalidInput) if operation == "import-profile" => {
                        obj.as_mut().set_notice(QString::from("profile-error"))
                    }
                    Err(Failure::InvalidProfile | Failure::InvalidInput | Failure::IoError) => {
                        obj.as_mut().set_notice(QString::from("file-error"))
                    }
                    Err(e) => {
                        if let Ok(doc) = crate::Document::read() {
                            obj.as_mut().show_settings(doc.lighting, &doc.library);
                        }
                        obj.as_mut().set_status_code(QString::from(e.code()));
                    }
                }
                obj.as_mut().set_busy(false);
                let next = obj.as_mut().rust_mut().pending.take();
                if let Some(next) = next {
                    obj.run(next);
                }
            });
        });
    }
    pub fn refresh(self: Pin<&mut Self>) {
        self.run(Action::Restore);
    }

    pub fn reload(mut self: Pin<&mut Self>) {
        if !*self.busy()
            && *self.available()
            && let Ok(doc) = crate::Document::read()
        {
            self.as_mut().show_settings(doc.lighting, &doc.library);
            if !*self.saving()
                && std::env::var_os("OMARCHY_LOOK_SCREENSHOT").is_none()
                && let Ok(prefs) = Preferences::load()
            {
                self.as_mut().set_preferences(encode(&prefs));
            }
        }
    }

    pub fn configure(mut self: Pin<&mut Self>, command: &QString) {
        let text = command.to_string();
        if text == "test-power" {
            self.run(Action::TestPower);
            return;
        }
        if text == "test-white" {
            self.run(Action::TestWhite);
            return;
        }
        match crate::parse_command(&text.split_whitespace().collect::<Vec<_>>()) {
            Ok(crate::Cli::Action(
                action @ (Action::Configure(_) | Action::Preview | Action::Restore | Action::Sync),
            )) => self.run(action),
            _ => self
                .as_mut()
                .set_status_code(QString::from(Failure::InvalidInput.code())),
        }
    }

    pub fn analyze(mut self: Pin<&mut Self>, force: bool) {
        if *self.analyzing() {
            self.as_mut().rust_mut().analyze_again = true;
            self.as_mut().rust_mut().force_again |= force;
            return;
        }
        self.as_mut().set_analyzing(true);
        let qt = self.qt_thread();
        std::thread::spawn(move || {
            let samples = crate::algorithms(force, true).to_string();
            let _ = qt.queue(move |mut obj| {
                if !obj.rust().analyze_again {
                    obj.as_mut().set_samples(QString::from(samples.as_str()));
                }
                obj.as_mut().set_analyzing(false);
                if std::mem::take(&mut obj.as_mut().rust_mut().analyze_again) {
                    let again = std::mem::take(&mut obj.as_mut().rust_mut().force_again);
                    obj.analyze(again);
                } else if force && obj.mode().to_string() == "wallpaper" && *obj.available() {
                    obj.run(Action::Sync);
                }
            });
        });
    }

    fn show_settings(
        mut self: Pin<&mut Self>,
        settings: Settings,
        library: &acer_kbd_core::policy::Library,
    ) {
        let details = crate::info(settings, library, *self.power_details()).to_string();
        self.as_mut().set_details(QString::from(details.as_str()));
        self.as_mut().set_enabled(settings.enabled);
        self.as_mut().set_mode(QString::from(settings.mode.name()));
        self.as_mut()
            .set_source(QString::from(settings.source.map_or("", Mode::name)));
        self.as_mut()
            .set_color(QString::from(settings.profile.color.to_string().as_str()));
        self.as_mut()
            .set_brightness(i32::from(settings.profile.brightness.get()));
    }

    pub fn choose_mode(self: Pin<&mut Self>, mode: &QString) {
        if let Ok(mode) = Mode::parse(&mode.to_string()) {
            self.run(Action::ChooseMode(mode));
        }
    }

    pub fn set_power(self: Pin<&mut Self>, power: bool) {
        if !*self.available() || *self.enabled() == power {
            return;
        }
        self.run(Action::Power(power));
    }

    pub fn choose_color(mut self: Pin<&mut Self>, color: &QString) {
        if self.mode().to_string() != "manual" || *self.busy() {
            return;
        }
        let color = match Color::parse(&color.to_string()) {
            Ok(value) => value,
            Err(error) => {
                self.as_mut().set_status_code(QString::from(error.code()));
                return;
            }
        };
        self.run(Action::ChooseColor(color));
    }

    pub fn choose_brightness(mut self: Pin<&mut Self>, level: i32) {
        let brightness = match u8::try_from(level)
            .ok()
            .and_then(|level| Level::try_from(level).ok())
        {
            Some(value) => value,
            None => {
                self.as_mut()
                    .set_status_code(QString::from(Failure::InvalidInput.code()));
                return;
            }
        };
        self.run(Action::ChooseBrightness(brightness));
    }

    fn run(mut self: Pin<&mut Self>, action: Action) {
        if *self.busy() {
            if matches!(
                action,
                Action::Power(false)
                    | Action::ChooseBrightness(_)
                    | Action::ChooseColor(_)
                    | Action::ChooseMode(_)
                    | Action::Configure(acer_kbd_core::options::Change::Algorithm(_))
            ) && self.rust().pending != Some(Action::Power(false))
            {
                self.as_mut().rust_mut().pending = Some(action);
                if std::env::var_os("OMARCHY_LOOK_SCREENSHOT").is_none() {
                    acer_kbd_core::cancel_transition();
                }
            }
            return;
        }
        if action != Action::Restore && !*self.available() {
            return;
        }
        self.as_mut().set_busy(true);
        self.as_mut().set_status_code(QString::default());
        let qt = self.qt_thread();
        std::thread::spawn(move || {
            // Offscreen inspection must never change a profile or the hardware.
            let start = std::time::Instant::now();
            let result = if std::env::var_os("OMARCHY_LOOK_SCREENSHOT").is_some() {
                let doc = crate::Document::read().unwrap_or_default();
                let mut settings = doc.lighting;
                if let Action::Configure(change) = action {
                    change.update(&mut settings);
                }
                let mode = match action {
                    Action::ChooseMode(mode) => mode,
                    _ => settings.mode,
                };
                Ok(Applied {
                    monitor_changed: false,
                    library: doc.library,
                    settings: settings.preview(mode),
                    reply: None,
                    save_failed: false,
                })
            } else {
                crate::execute(action, false)
            };
            let elapsed = start.elapsed().as_millis() as i32;
            let _ = qt.queue(move |mut object| {
                object.as_mut().set_elapsed(elapsed);
                match result {
                    Ok(applied) => {
                        object.as_mut().set_available(true);
                        object
                            .as_mut()
                            .show_settings(applied.settings, &applied.library);
                        if let Action::ChooseColor(color) = action
                            && !applied.save_failed
                        {
                            let mut prefs =
                                Preferences::parse(object.preferences().to_string().as_bytes())
                                    .unwrap_or_default();
                            prefs.recent.retain(|c| *c != color);
                            prefs.recent.insert(0, color);
                            prefs.recent.truncate(10);
                            object.as_mut().customize(&encode(&prefs));
                        }
                        if applied.save_failed {
                            object
                                .as_mut()
                                .set_status_code(QString::from(Failure::SaveFailed.code()));
                        }
                    }
                    Err(failure) => {
                        if let Ok(saved) = crate::Document::read() {
                            object
                                .as_mut()
                                .show_settings(saved.lighting, &saved.library);
                        }
                        if action == Action::Restore
                            && !matches!(failure, Failure::MonitorUnavailable)
                        {
                            object.as_mut().set_available(false);
                        }
                        object
                            .as_mut()
                            .set_status_code(QString::from(failure.code()));
                    }
                }
                object.as_mut().set_busy(false);
                let next = object.as_mut().rust_mut().pending.take();
                if let Some(next) = next {
                    object.run(next);
                }
            });
        });
    }
}

use crate::{Color, Failure, Mode, Settings, config_dir};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, OpenOptions},
    io::{Read, Write},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Preferences {
    pub palettes: std::collections::BTreeMap<String, crate::effects::Stops>,
    pub appearance: String,
    pub language: String,
    pub animations: bool,
    pub keyboard: bool,
    pub remember: bool,
    pub restore: bool,
    pub width: u16,
    pub height: u16,
    pub favorites: Vec<Color>,
    pub recent: Vec<Color>,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            palettes: Default::default(),
            appearance: "omarchy".into(),
            language: "system".into(),
            animations: true,
            keyboard: true,
            remember: true,
            restore: true,
            width: 852,
            height: 688,
            favorites: vec![],
            recent: vec![],
        }
    }
}

fn read(path: &Path) -> Result<Vec<u8>, Failure> {
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK)
        .open(path)
        .map_err(|_| Failure::IoError)?;
    if !file.metadata().is_ok_and(|m| m.is_file()) {
        return Err(Failure::IoError);
    }
    let mut bytes = vec![];
    let limit = if path.file_name().is_some_and(|s| s == "interface.json") {
        65536
    } else {
        1_048_576
    };
    file.take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| Failure::IoError)?;
    if bytes.len() as u64 > limit {
        return Err(Failure::InvalidProfile);
    }
    Ok(bytes)
}

fn write(path: &Path, data: &impl Serialize) -> Result<(), Failure> {
    let save = || -> std::io::Result<()> {
        let mut file = tempfile::NamedTempFile::new_in(path.parent().unwrap_or(Path::new(".")))?;
        let mut bytes = serde_json::to_vec_pretty(data)?;
        bytes.push(b'\n');
        file.write_all(&bytes)?;
        file.as_file().sync_all()?;
        file.persist(path)?;
        Ok(())
    };
    save().map_err(|_| Failure::IoError)
}

impl Preferences {
    fn path() -> Result<PathBuf, Failure> {
        Ok(config_dir()
            .ok_or(Failure::IoError)?
            .join("acer-kbd/interface.json"))
    }

    fn valid(&self) -> bool {
        self.palettes.len() <= 24
            && self
                .palettes
                .keys()
                .all(|n| !n.trim().is_empty() && n.len() <= 96 && !n.chars().any(char::is_control))
            && matches!(self.language.as_str(), "system" | "en" | "ru")
            && matches!(
                self.appearance.as_str(),
                "omarchy" | "light" | "dark" | "system"
            )
            && (380..=16384).contains(&self.width)
            && (390..=16384).contains(&self.height)
            && [&self.favorites, &self.recent].iter().all(|list| {
                list.len() <= 10 && list.iter().enumerate().all(|(i, c)| !list[..i].contains(c))
            })
    }

    pub fn parse(bytes: &[u8]) -> Result<Self, Failure> {
        serde_json::from_slice(bytes)
            .ok()
            .filter(Self::valid)
            .ok_or(Failure::InvalidProfile)
    }

    pub fn load() -> Result<Self, Failure> {
        let path = Self::path()?;
        if !path.try_exists().map_err(|_| Failure::IoError)? {
            return Ok(Self::default());
        }
        Self::parse(&read(&path)?)
    }

    fn lock(path: &Path) -> Result<fs::File, Failure> {
        let dir = path.parent().ok_or(Failure::IoError)?;
        fs::create_dir_all(dir).map_err(|_| Failure::IoError)?;
        crate::lock_file(&dir.join("interface.lock"))
    }

    // Called at login/open only. Preserve the invalid file before replacing
    // it and never assume the user opted into login restore on parse failure.
    pub fn repair() -> Result<(), Failure> {
        let path = Self::path()?;
        if Self::load() != Err(Failure::InvalidProfile) {
            return Ok(());
        }
        let _guard = Self::lock(&path)?;
        if Self::load() != Err(Failure::InvalidProfile) {
            return Ok(());
        }
        let mut copy = tempfile::Builder::new()
            .prefix("damaged-interface-")
            .suffix(".json")
            .tempfile_in(path.parent().unwrap())
            .map_err(|_| Failure::IoError)?;
        let mut source = fs::File::open(&path).map_err(|_| Failure::IoError)?;
        std::io::copy(&mut source, &mut copy).map_err(|_| Failure::IoError)?;
        copy.as_file().sync_all().map_err(|_| Failure::IoError)?;
        copy.keep().map_err(|_| Failure::IoError)?;
        let mut prefs = Backup::latest().map(|b| b.interface).unwrap_or_default();
        prefs.restore = false;
        write(&path, &prefs)?;
        eprintln!("Recovered interface.json; login restore disabled. Original retained.");
        Ok(())
    }

    pub fn save(&self) -> Result<(), Failure> {
        let path = Self::path()?;
        let _guard = Self::lock(&path)?;
        if Self::load().as_ref() == Ok(self) {
            return Ok(());
        }
        write(&path, self)
    }

    // Merge edits made in different windows. A stale selection must not
    // silently replace another window's palette or re-add a removed favorite.
    fn merge(&mut self, before: &Self, after: &Self) -> Result<(), Failure> {
        macro_rules! fields {
            ($($field:ident),*) => { $(if before.$field!=after.$field { self.$field=after.$field.clone(); })* };
        }
        fields!(
            appearance, language, animations, keyboard, remember, restore, width, height
        );
        for key in before.palettes.keys().chain(after.palettes.keys()) {
            let old = before.palettes.get(key);
            let new = after.palettes.get(key);
            if old == new || self.palettes.get(key) == new {
                continue;
            }
            if self.palettes.get(key) != old {
                return Err(Failure::InvalidInput);
            }
            if let Some(colors) = new {
                self.palettes.insert(key.clone(), *colors);
            } else {
                self.palettes.remove(key);
            }
        }
        if self.favorites == before.favorites {
            self.favorites.clone_from(&after.favorites);
        } else if before.favorites != after.favorites {
            self.favorites
                .retain(|c| !before.favorites.contains(c) || after.favorites.contains(c));
            for c in after.favorites.iter().rev() {
                if !before.favorites.contains(c) && !self.favorites.contains(c) {
                    self.favorites.insert(0, *c);
                }
            }
        }
        if before.recent != after.recent
            && let Some(&c) = after.recent.first()
        {
            self.recent.retain(|v| *v != c);
            self.recent.insert(0, c);
            self.recent.truncate(10);
        }
        self.valid().then_some(()).ok_or(Failure::InvalidInput)
    }

    pub fn update(before: &Self, after: &Self) -> Result<Self, Failure> {
        let path = Self::path()?;
        let _guard = Self::lock(&path)?;
        let mut live = Self::load()?;
        let original = live.clone();
        if live == *before {
            live = after.clone();
        } else {
            live.merge(before, after)?;
        }
        if live != original {
            write(&path, &live)?;
        }
        Ok(live)
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Backup {
    format: String,
    pub lighting: Settings,
    #[serde(default)]
    pub library: crate::policy::Library,
    pub interface: Preferences,
}

impl Backup {
    const FORMAT: &'static str = "acer-kbd/2";

    fn snapshots(dir: &Path) -> Vec<PathBuf> {
        let mut files: Vec<_> = fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|f| f.file_type().is_ok_and(|t| t.is_file()))
            .map(|f| f.path())
            .filter(|p| {
                p.file_stem()
                    .and_then(|s| s.to_str())
                    .is_some_and(|s| s.len() == 32 && s.bytes().all(|b| b.is_ascii_digit()))
                    && p.extension().is_some_and(|s| s == "json")
            })
            .collect();
        files.sort_unstable();
        files
    }

    // Called with the profile lock held. State in XDG_RUNTIME_DIR, including
    // the current power tier, is never replayed from an archive.
    pub(crate) fn snapshot(app: &Path, doc: &crate::policy::Document) -> Result<(), Failure> {
        let dir = app.join("backups");
        let interface = app.join("interface.json");
        let data = Self {
            format: Self::FORMAT.into(),
            lighting: doc.lighting.persistent(),
            library: doc.library.clone(),
            interface: if interface.exists() {
                Preferences::parse(&read(&interface)?)?
            } else {
                Preferences::default()
            },
        };
        use std::os::unix::fs::DirBuilderExt;
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&dir)
            .map_err(|_| Failure::IoError)?;
        let old = Self::snapshots(&dir);
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|_| Failure::IoError)?
            .as_nanos();
        let previous = old
            .last()
            .and_then(|p| p.file_stem()?.to_str()?.parse::<u128>().ok())
            .unwrap_or_default();
        let next = stamp.max(previous + 1);
        write(&dir.join(format!("{next:032}.json")), &data)?;
        for path in old.iter().rev().skip(4) {
            fs::remove_file(path).map_err(|_| Failure::IoError)?;
        }
        Ok(())
    }

    pub fn latest() -> Result<Self, Failure> {
        let app = config_dir().ok_or(Failure::IoError)?.join("acer-kbd");
        Self::snapshots(&app.join("backups"))
            .iter()
            .rev()
            .find_map(|p| Self::import(p).ok())
            .ok_or(Failure::InvalidProfile)
    }

    fn destination(path: &Path) -> Result<(), Failure> {
        if !path.is_absolute() || path.extension().is_none_or(|s| s != "json") {
            return Err(Failure::InvalidInput);
        }
        let parent = path
            .parent()
            .ok_or(Failure::IoError)?
            .canonicalize()
            .map_err(|_| Failure::IoError)?;
        let live = Preferences::path()?;
        if live.parent().and_then(|d| d.canonicalize().ok()).as_ref() == Some(&parent)
            && matches!(
                path.file_name().and_then(|s| s.to_str()),
                Some("interface.json" | "profile.json" | "profile.lock")
            )
        {
            return Err(Failure::InvalidInput);
        }
        Ok(())
    }

    pub fn export(path: &Path, interface: Preferences) -> Result<(), Failure> {
        Self::destination(path)?;
        let mut document = crate::policy::Document::read()?;
        document.lighting.state = Default::default();
        document.lighting.interrupted_rgb = None;
        write(
            path,
            &Self {
                format: Self::FORMAT.into(),
                lighting: document.lighting,
                library: document.library,
                interface,
            },
        )
    }

    pub fn import(path: &Path) -> Result<Self, Failure> {
        let mut data: Self =
            serde_json::from_slice(&read(path)?).map_err(|_| Failure::InvalidProfile)?;
        if !matches!(data.format.as_str(), Self::FORMAT | "acer-kbd/1")
            || !data.lighting.valid()
            || !data.interface.valid()
            || !data.library.valid()
            || data.lighting.automation.periods == data.library.periods.is_empty()
        {
            return Err(Failure::InvalidProfile);
        }
        // Never replay another machine's power tier or unfinished transition.
        data.lighting.active_power = Default::default();
        data.lighting.state = Default::default();
        data.lighting.interrupted_rgb = None;
        if data.lighting.mode == Mode::Manual {
            data.lighting.manual_color = None;
        }
        Ok(data)
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProfileFile {
    format: String,
    name: String,
    preset: crate::policy::Preset,
}

impl ProfileFile {
    const FORMAT: &'static str = "acer-kbd/profile/1";
    pub fn export(path: &Path, name: String) -> Result<(), Failure> {
        Backup::destination(path)?;
        let doc = crate::policy::Document::read()?;
        let preset = *doc
            .library
            .profiles
            .get(&name)
            .ok_or(Failure::InvalidProfile)?;
        write(
            path,
            &Self {
                format: Self::FORMAT.into(),
                name,
                preset,
            },
        )
    }
    pub fn import(path: &Path) -> Result<crate::policy::Edit, Failure> {
        let data: Self =
            serde_json::from_slice(&read(path)?).map_err(|_| Failure::InvalidProfile)?;
        if data.format != Self::FORMAT {
            return Err(Failure::InvalidProfile);
        }
        Ok(crate::policy::Edit::Import {
            name: data.name,
            preset: data.preset,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edits_from_quick_and_main_windows_preserve_unrelated_values() {
        let before = Preferences::default();
        let mut live = Preferences {
            language: "ru".into(),
            favorites: vec![Color::DEFAULT],
            ..before.clone()
        };
        live.palettes
            .insert("desk".into(), crate::effects::Effect::default().colors);
        let mut edit = Preferences {
            width: 949,
            ..before.clone()
        };
        edit.palettes
            .insert("evening".into(), crate::effects::Effect::default().colors);
        live.merge(&before, &edit).unwrap();
        assert_eq!(
            (live.language.as_str(), live.width, live.palettes.len()),
            ("ru", 949, 2)
        );
        assert_eq!(live.favorites, [Color::DEFAULT]);
    }

    #[test]
    fn rotation_keeps_five_and_excludes_session_state() {
        let root = tempfile::tempdir().unwrap();
        let mut doc = crate::policy::Document::default();
        doc.lighting.state.locked = true;
        for v in 1..=7 {
            doc.lighting.profile.brightness = crate::Level(v);
            Backup::snapshot(root.path(), &doc).unwrap();
        }
        let files = Backup::snapshots(&root.path().join("backups"));
        assert_eq!(files.len(), 5);
        assert_eq!(
            Backup::import(&files[0])
                .unwrap()
                .lighting
                .profile
                .brightness
                .get(),
            3
        );
        assert!(!Backup::import(&files[4]).unwrap().lighting.state.locked);
    }

    #[test]
    fn backup_validates_both_sections_before_applying_anything() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.json");
        let mut data = Backup {
            library: Default::default(),
            format: Backup::FORMAT.into(),
            interface: Preferences {
                language: "ru".into(),
                favorites: vec![Color::DEFAULT],
                ..Default::default()
            },
            lighting: Settings {
                interrupted_rgb: Some(Color::DEFAULT),
                enabled: false,
                ..Default::default()
            },
        };
        write(&path, &data).unwrap();
        let restored = Backup::import(&path).unwrap();
        assert_eq!(restored.interface, data.interface);
        assert!(!restored.lighting.enabled);
        assert_eq!(restored.lighting.interrupted_rgb, None);
        data.lighting.power.low.threshold = 5;
        write(&path, &data).unwrap();
        assert!(Backup::import(&path).is_err());
        data.lighting = Settings::default();
        data.interface.favorites.push(Color::DEFAULT);
        write(&path, &data).unwrap();
        assert!(Backup::import(&path).is_err());
        fs::write(&path, vec![b' '; 65537]).unwrap();
        assert!(Backup::import(&path).is_err());
    }
}

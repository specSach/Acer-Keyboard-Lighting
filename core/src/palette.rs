use crate::{Color, Mode};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{Read, Seek, Write},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::Mutex,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Algorithm {
    Dominant,
    #[default]
    Vibrant,
    Average,
    Muted,
    DarkVibrant,
    Complementary,
}

impl Algorithm {
    pub const ALL: [Self; 6] = [
        Self::Dominant,
        Self::Vibrant,
        Self::Average,
        Self::Muted,
        Self::DarkVibrant,
        Self::Complementary,
    ];
    pub fn parse(name: &str) -> Result<Self, crate::Failure> {
        Self::ALL
            .into_iter()
            .find(|a| a.name() == name)
            .ok_or(crate::Failure::InvalidInput)
    }
    pub fn name(self) -> &'static str {
        [
            "dominant",
            "vibrant",
            "average",
            "muted",
            "dark-vibrant",
            "complementary",
        ][self as usize]
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Wallpaper {
    pub algorithm: Algorithm,
    #[serde(default)]
    pub region: Region,
    #[serde(default)]
    pub prefer: Option<Color>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Region {
    #[default]
    Full,
    Top,
    Center,
    Bottom,
}

#[derive(Clone, Copy, Deserialize, Serialize)]
pub struct Analysis {
    areas: [Area; 4],
}

#[derive(Clone, Copy, Deserialize, Serialize)]
struct Area {
    colors: Option<[Color; 6]>,
    accents: [Option<Color>; 6],
}

impl Analysis {
    fn new(pixels: &[u8]) -> Self {
        let third = 96 * 18 * 3;
        Self {
            areas: [
                pixels,
                &pixels[..third],
                &pixels[third..2 * third],
                &pixels[2 * third..],
            ]
            .map(region),
        }
    }

    pub fn colors(&self, options: Wallpaper) -> Option<[Color; 6]> {
        let area = self.areas[options.region as usize];
        let mut colors = area.colors?;
        if let Some(target) = options.prefer {
            let distance = |color: &Color| {
                color
                    .0
                    .iter()
                    .zip(target.0)
                    .map(|(a, b)| (i32::from(*a) - i32::from(b)).pow(2))
                    .sum::<i32>()
            };
            if let Some(near) = area.accents.into_iter().flatten().min_by_key(distance) {
                colors[Algorithm::Vibrant as usize] = near;
            }
        }
        Some(colors)
    }
    pub fn gradient(&self, options: Wallpaper) -> Vec<Color> {
        let mut stops: Vec<_> = self.areas[options.region as usize]
            .accents
            .into_iter()
            .flatten()
            .collect();
        if let Some(colors) = self.colors(options) {
            if stops.len() < 2 {
                return colors.to_vec();
            }
            if let Some(i) = stops
                .iter()
                .position(|c| *c == colors[Algorithm::Vibrant as usize])
            {
                stops.rotate_left(i);
            }
        }
        stops
    }
}

pub fn current_dir() -> Option<PathBuf> {
    std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/state/omarchy/current"))
}

fn theme_color(current: &Path) -> Option<Color> {
    let theme = current.join("theme");
    if let Ok(rgb) = fs::read_to_string(theme.join("keyboard.rgb"))
        && let Ok(color) = Color::parse(rgb.trim())
    {
        return Some(color);
    }
    let colors = fs::read_to_string(theme.join("colors.toml")).ok()?;
    colors.lines().find_map(|line| {
        let (key, value) = line.split_once('=')?;
        if key.trim() != "accent" {
            return None;
        }
        let value = value.trim().trim_start_matches(['\'', '"']);
        Color::parse(value.split(['\'', '"', ' ', '\t']).next()?).ok()
    })
}

// Each bin covers 15 degrees of hue. Weight by chroma squared so a small,
// bright subject can beat a large expanse of almost-black or grey pixels.
#[cfg(test)]
fn analyze(pixels: &[u8]) -> Option<[Color; 6]> {
    region(pixels).colors
}

fn region(pixels: &[u8]) -> Area {
    let mut bins = [[[0.0_f64; 4]; 24]; 3];
    let mut all = [0.0; 4];
    for pixel in pixels.as_chunks::<3>().0 {
        let [r, g, b] = pixel.map(f64::from);
        for (sum, v) in all.iter_mut().zip([r, g, b, 1.0]) {
            *sum += v;
        }
        let high = r.max(g).max(b);
        let chroma = high - r.min(g).min(b);
        if chroma < 18.0 || high < 40.0 {
            continue;
        }
        let hue = if high == r {
            (g - b) / chroma
        } else if high == g {
            2.0 + (b - r) / chroma
        } else {
            4.0 + (r - g) / chroma
        };
        let index = (hue.rem_euclid(6.0) * 4.0).round() as usize % bins[0].len();
        let dark = (chroma / high).powi(2) * (1.0 - (high - 120.0).abs() / 160.0).powi(2);
        for (group, weight) in bins.iter_mut().zip([1.0, chroma * chroma, dark]) {
            for (sum, value) in group[index].iter_mut().zip([r, g, b, 1.0]) {
                *sum += weight * value;
            }
        }
    }
    fn normalize([r, g, b, weight]: [f64; 4], minimum: f64, maximum: f64) -> Color {
        let peak = r.max(g).max(b);
        let scale = (peak / weight).clamp(minimum, maximum) / peak;
        Color([r, g, b].map(|v| (v * scale).round() as u8))
    }
    let [largest, vivid, dark] = bins.map(|group| {
        group
            .into_iter()
            .max_by(|a, b| a[3].total_cmp(&b[3]))
            .unwrap()
    });
    if vivid[3] == 0.0 {
        return Area {
            colors: None,
            accents: [None; 6],
        };
    }
    // Greedy separation in hue space keeps neighboring bins of the same
    // object from crowding out smaller accents in the wallpaper.
    let mut ranked = bins[1];
    let mut accents = [None; 6];
    for stop in &mut accents {
        let (i, &sample) = ranked
            .iter()
            .enumerate()
            .max_by(|a, b| a.1[3].total_cmp(&b.1[3]))
            .unwrap();
        if sample[3] < vivid[3] * 0.015 {
            break;
        }
        *stop = Some(normalize(sample, 200., 255.));
        for offset in 22..=26 {
            ranked[(i + offset) % 24][3] = 0.;
        }
    }
    let vibrant = normalize(vivid, 200.0, 255.0);
    let max = *vibrant.0.iter().max().unwrap();
    let min = *vibrant.0.iter().min().unwrap();
    // Reflect channels around the midpoint of the hue's range: a 180° hue
    // rotation with the same saturation and value (unlike RGB inversion).
    let opposite = Color(vibrant.0.map(|v| max - v + min));
    let muted = Color(vibrant.0.map(|v| (v as f64 * 0.44 + 125.0).round() as u8));
    Area {
        accents,
        colors: Some([
            normalize(largest, 200.0, 255.0),
            vibrant,
            normalize(all, 165.0, 255.0),
            muted,
            normalize(dark, 110.0, 165.0),
            opposite,
        ]),
    }
}

fn webp(path: &Path, preview: bool, cached: Option<Analysis>) -> Option<(Analysis, Vec<u8>)> {
    unsafe extern "C" {
        fn kbd_webp(
            input: *const u8,
            len: usize,
            pixels: *mut u8,
            rgb: *mut u8,
            w: *mut i32,
            h: *mut i32,
        ) -> i32;
        fn kbd_thumbnail(rgb: *const u8, w: i32, h: i32, jpeg: *mut u8, capacity: usize) -> usize;
    }
    let mut file = fs::File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    if !(12..=16 * 1024 * 1024).contains(&len) {
        return None;
    }
    let mut data = vec![0; 12];
    file.read_exact(&mut data).ok()?;
    if &data[..4] != b"RIFF" || &data[8..] != b"WEBP" {
        return None;
    }
    data.resize(len as usize, 0);
    file.read_exact(&mut data[12..]).ok()?;
    let mut rgb = preview.then(|| vec![0; 768 * 432 * 3 + 64]);
    let mut pixels = [0; 96 * 54 * 3 + 64];
    let (mut width, mut height) = (0, 0);
    // The adapter bounds both dimensions to the allocated RGB surface.
    if unsafe {
        kbd_webp(
            data.as_ptr(),
            data.len(),
            if preview && cached.is_some() {
                std::ptr::null_mut()
            } else {
                pixels.as_mut_ptr()
            },
            rgb.as_mut()
                .map_or(std::ptr::null_mut(), |v| v.as_mut_ptr()),
            &mut width,
            &mut height,
        )
    } == 0
    {
        return None;
    }
    let result = cached.unwrap_or_else(|| Analysis::new(&pixels[..96 * 54 * 3]));
    let mut jpeg = Vec::new();
    if let Some(rgb) = rgb {
        jpeg.resize(1_200_000, 0);
        // The encoder has a fixed-capacity buffer and may not reallocate it.
        let len =
            unsafe { kbd_thumbnail(rgb.as_ptr(), width, height, jpeg.as_mut_ptr(), jpeg.len()) };
        jpeg.truncate(len);
        jpeg.shrink_to_fit();
    }
    Some((result, jpeg))
}

fn decode(path: &Path, preview: bool, cached: Option<Analysis>) -> Option<(Analysis, Vec<u8>)> {
    if !path.is_file() {
        return None;
    }
    if let Some(image) = webp(path, preview, cached) {
        return Some(image);
    }
    // Decode one small frame, including for video wallpapers. A temporary
    // anonymous file avoids blocking on a full pipe while enforcing a timeout.
    let mut frame = tempfile::tempfile().ok()?;
    let mut jpeg = preview.then(tempfile::tempfile).transpose().ok()?;
    let mut cmd = Command::new("/usr/bin/ffmpeg");
    cmd.args([
        "-nostdin",
        "-v",
        "quiet",
        "-threads",
        "1",
        "-filter_threads",
        "1",
    ])
    .args(["-protocol_whitelist", "file", "-i"])
    .arg(path);
    if cached.is_none() {
        cmd.args(["-map", "0:v:0", "-frames:v", "1", "-threads", "1"])
            .args([
                "-vf",
                "scale=96:54:flags=area",
                "-pix_fmt",
                "rgb24",
                "-f",
                "rawvideo",
                "pipe:1",
            ]);
    }
    // Both outputs share a single decoder. With logging silenced the second
    // output descriptor is reserved for the optional, GUI-only thumbnail.
    if let Some(file) = &jpeg {
        cmd.stderr(file.try_clone().ok()?);
        cmd.args(["-map", "0:v:0", "-frames:v", "1", "-threads", "1"]);
        cmd.args([
            "-vf",
            "scale=800:450:force_original_aspect_ratio=decrease:flags=area",
            "-q:v",
            "3",
            "-f",
            "mjpeg",
            "pipe:2",
        ]);
    } else {
        cmd.stderr(Stdio::null());
    }
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(frame.try_clone().ok()?)
        .spawn()
        .ok()?;
    let original = image_key(path);
    let changes = crate::wait::Changes::new(path).and_then(|watch| {
        watch.add(path.parent()?)?;
        Some(watch)
    });
    let status = crate::wait::until(
        &mut child,
        Duration::from_secs(3),
        changes,
        || image_key(path) != original,
        25,
    );
    if !matches!(status,Ok(Some(s)) if s.success()) {
        let _ = child.kill();
        let _ = child.wait();
        return None;
    }
    let result = if let Some(result) = cached {
        result
    } else {
        let mut pixels = [0; 96 * 54 * 3];
        frame.rewind().ok()?;
        frame.read_exact(&mut pixels).ok()?;
        Analysis::new(&pixels)
    };
    let mut thumbnail = Vec::new();
    if let Some(file) = &mut jpeg {
        file.rewind().ok()?;
        file.take(2_000_000).read_to_end(&mut thumbnail).ok()?;
        if !thumbnail.starts_with(&[0xff, 0xd8]) {
            thumbnail.clear();
        }
    }
    Some((result, thumbnail))
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImageKey(u64, u64, u64, i64, i64, i64, i64);

pub fn signature(current: Option<&Path>) -> Option<[Option<ImageKey>; 4]> {
    let current = current?;
    Some(
        [
            "theme.name",
            "theme/keyboard.rgb",
            "theme/colors.toml",
            "background",
        ]
        .map(|p| image_key(&current.join(p))),
    )
}

fn image_key(path: &Path) -> Option<ImageKey> {
    let m = path.metadata().ok()?;
    m.is_file().then(|| {
        ImageKey(
            m.dev(),
            m.ino(),
            m.len(),
            m.mtime(),
            m.mtime_nsec(),
            m.ctime(),
            m.ctime_nsec(),
        )
    })
}

// The GUI and systemd oneshot have distinct address spaces. Persist only
// versioned identities and palettes. Thumbnails never leave process memory.
type Entries = Vec<(ImageKey, Analysis, Option<[u8; 32]>)>;
// Omarchy copies a theme into `current` on each switch. The inode changes,
// even when the wallpaper is byte-identical. Bound hashing to small files.
fn fingerprint(path: &Path, key: ImageKey) -> Option<[u8; 32]> {
    use sha2::{Digest, Sha256};
    if key.2 > 8 * 1024 * 1024 {
        return None;
    }
    let mut hash = Sha256::new();
    let mut file = fs::File::open(path).ok()?.take(key.2);
    if std::io::copy(&mut file, &mut hash).ok()? != key.2 {
        return None;
    }
    Some(hash.finalize().into())
}
struct Cache {
    entries: Entries,
    revision: Option<ImageKey>,
}
static MEMORY: Mutex<Cache> = Mutex::new(Cache {
    entries: Vec::new(),
    revision: None,
});
static THUMB: Mutex<Option<(ImageKey, Vec<u8>)>> = Mutex::new(None);
// Single flight for concurrent requests for the same wallpaper, including
// the GUI-only thumbnail. Hot hits never queue behind an unrelated decode.
static DECODING: [Mutex<()>; 16] = [const { Mutex::new(()) }; 16];

fn cache_dir() -> Option<PathBuf> {
    if cfg!(test) || std::env::var_os("OMARCHY_LOOK_SCREENSHOT").is_some() {
        return None;
    }
    let dir = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".cache")))?
        .join("acer-kbd");
    fs::create_dir_all(&dir).ok()?;
    Some(dir)
}

pub fn clear() -> bool {
    let session = session_cache();
    let mut memory = MEMORY.lock().unwrap();
    memory.entries.clear();
    memory.revision = None;
    *THUMB.lock().unwrap() = None;
    let Some(_guard) = session else {
        return false;
    };
    cache_dir().is_some_and(|d| match fs::remove_file(d.join("palettes-v2.json")) {
        Ok(()) => true,
        Err(e) => e.kind() == std::io::ErrorKind::NotFound,
    })
}

fn stored() -> Entries {
    let read = || {
        let file = fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(cache_dir()?.join("palettes-v2.json"))
            .ok()?;
        if !file.metadata().ok()?.is_file() {
            return None;
        }
        let mut bytes = vec![];
        file.take(196608).read_to_end(&mut bytes).ok()?;
        serde_json::from_slice::<Entries>(&bytes)
            .ok()
            .filter(|v| v.len() <= 128)
    };
    read().unwrap_or_default()
}

pub fn count() -> usize {
    stored().len()
}

thread_local! {static HIT:std::cell::Cell<bool>=const {std::cell::Cell::new(false)};}
pub fn cache_hit() -> bool {
    HIT.get()
}

fn session_cache() -> Option<fs::File> {
    let dir = cache_dir()?;
    if !dir.is_absolute() || cfg!(test) || std::env::var_os("OMARCHY_LOOK_SCREENSHOT").is_some() {
        return None;
    }
    let file = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(dir.join("palettes.lock"))
        .ok()?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    let start = Instant::now();
    loop {
        match file.try_lock() {
            Ok(()) => return Some(file),
            Err(fs::TryLockError::WouldBlock) if start.elapsed() < Duration::from_millis(350) => {
                std::thread::sleep(Duration::from_millis(15))
            }
            _ => return None,
        }
    }
}

pub fn analysis(path: &Path, force: bool, preview: bool) -> Option<(Analysis, Vec<u8>)> {
    HIT.set(false);
    let key = image_key(path)?;
    let _flight = DECODING[(key.1 as usize) % DECODING.len()].lock().ok()?;
    let memory = MEMORY.lock().ok()?;
    if !force && let Some((_, result, _)) = memory.entries.iter().find(|(k, ..)| *k == key) {
        if !preview {
            HIT.set(true);
            return Some((*result, vec![]));
        }
        if let Some((k, thumb)) = &*THUMB.lock().ok()?
            && *k == key
        {
            HIT.set(true);
            return Some((*result, thumb.clone()));
        }
    }
    drop(memory);
    let session = session_cache();
    let mut memory = MEMORY.lock().ok()?;
    if session.is_some() {
        let revision = cache_dir().and_then(|d| image_key(&d.join("palettes-v2.json")));
        if revision.is_none() || revision != memory.revision {
            memory.entries = stored();
            memory.revision = revision;
        }
    }
    let direct = memory
        .entries
        .iter()
        .find(|(k, ..)| *k == key && !force)
        .map(|(_, v, _)| *v);
    drop(memory);
    let digest = if direct.is_none() && session.is_some() {
        fingerprint(path, key)
    } else {
        None
    };
    let mut memory = MEMORY.lock().ok()?;
    let cached = direct.or_else(|| {
        if force {
            return None;
        }
        let hash = digest?;
        memory
            .entries
            .iter()
            .find(|(_, _, old)| *old == Some(hash))
            .map(|(_, value, _)| *value)
    });
    if let Some(result) = cached {
        HIT.set(true);
        if direct.is_none() {
            if image_key(path) != Some(key) {
                return None;
            }
            remember(&mut memory, key, result, digest, true);
        }
        drop(session);
        drop(memory);
        if !preview {
            return Some((result, Vec::new()));
        }
        if let Some((k, thumb)) = &*THUMB.lock().ok()?
            && *k == key
        {
            return Some((result, thumb.clone()));
        }
        let (_, thumb) = decode(path, true, cached).unwrap_or((result, vec![]));
        if image_key(path) != Some(key) {
            return None;
        }
        *THUMB.lock().ok()? = Some((key, thumb.clone()));
        return Some((result, thumb));
    }
    // Keep the cross-process lease so the desktop oneshot can reuse this
    // result, but don't block a cached lookup during the external decoder.
    drop(memory);
    let (result, thumbnail) = decode(path, preview, None)?;
    let mut memory = MEMORY.lock().ok()?;
    if image_key(path) != Some(key) {
        return None;
    }
    remember(&mut memory, key, result, digest, session.is_some());
    if preview {
        *THUMB.lock().ok()? = Some((key, thumbnail.clone()));
    }
    Some((result, thumbnail))
}

fn remember(
    memory: &mut Cache,
    key: ImageKey,
    result: Analysis,
    digest: Option<[u8; 32]>,
    persist: bool,
) {
    memory
        .entries
        .retain(|(old, _, hash)| *old != key && (digest.is_none() || *hash != digest));
    memory.entries.insert(0, (key, result, digest));
    memory.entries.truncate(128);
    if persist
        && let Some(dir) = cache_dir()
        && let Ok(mut file) = tempfile::NamedTempFile::new_in(&dir)
        && let Ok(data) = serde_json::to_vec(&memory.entries)
        && file.write_all(&data).is_ok()
    {
        let path = dir.join("palettes-v2.json");
        memory.revision = file.persist(&path).ok().and_then(|_| image_key(&path));
    }
}

pub(super) fn automatic(current: &Path, mode: Mode, options: Wallpaper) -> Option<(Mode, Color)> {
    if mode == Mode::Wallpaper
        && let Some(colors) = analysis(&current.join("background"), false, false)
            .and_then(|(image, _)| image.colors(options))
    {
        return Some((Mode::Wallpaper, colors[options.algorithm as usize]));
    }
    theme_color(current).map(|color| (Mode::Theme, color))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn regions_and_distinct_accents_share_one_decode() {
        let pixels: Vec<_> = [[255, 0, 0], [0, 255, 0], [0, 0, 255]]
            .into_iter()
            .flat_map(|rgb| rgb.repeat(96 * 18))
            .collect();
        let image = Analysis::new(&pixels);
        let options = Wallpaper {
            prefer: Some(Color([247, 6, 6])),
            ..Default::default()
        };
        let gradient = image.gradient(options);
        assert_eq!(gradient.len(), 3);
        assert_eq!(gradient[0], Color([255, 0, 0]));
        let center = Wallpaper {
            region: Region::Center,
            ..options
        };
        assert_eq!(
            image.colors(center).unwrap()[Algorithm::Vibrant as usize],
            Color([0, 255, 0])
        );
    }
    fn dominant(pixels: &[u8]) -> Option<Color> {
        analyze(pixels).map(|p| p[Algorithm::Vibrant as usize])
    }

    #[test]
    fn algorithms_distinguish_population_chroma_and_darkness() {
        let mut pixels = [130, 155, 210].repeat(6);
        pixels.extend([255, 0, 0].repeat(2));
        pixels.extend([0, 125, 0].repeat(3));
        let [popular, vivid, average, soft, deep, opposite] = analyze(&pixels).unwrap();
        assert_eq!(popular, Color([130, 155, 210]));
        assert_eq!(vivid, Color([255, 0, 0]));
        assert_eq!(deep, Color([0, 125, 0]));
        assert_eq!(opposite, Color([0, 255, 255]));
        assert!(soft.0[1] > 100 && soft.0[0] > soft.0[1]);
        assert_ne!(average, vivid);
        assert_eq!(analyze(&[0; 300]), None);
    }

    #[test]
    fn vivid_subject_beats_dark_background_and_an_isolated_outlier() {
        let mut pixels = [24, 24, 36].repeat(500);
        pixels.extend([125, 160, 240].repeat(20));
        pixels.extend([255, 0, 0]);
        assert_eq!(dominant(&pixels), Some(Color([125, 160, 240])));
        assert_eq!(dominant(&[0, 20, 50]), Some(Color([0, 80, 200])));
        assert_eq!(dominant(&[8, 8, 8, 255, 255, 255]), None);
    }

    #[test]
    fn cached_webp_preview_keeps_the_exact_palette_and_a_valid_jpeg() {
        let dir = tempfile::tempdir().unwrap();
        let background = dir.path().join("background.webp");
        let status = Command::new("/usr/bin/ffmpeg")
            .args([
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "testsrc2=size=1280x720",
                "-frames:v",
                "1",
                "-threads",
                "1",
                "-c:v",
                "libwebp",
            ])
            .arg(&background)
            .status()
            .unwrap();
        assert!(status.success());
        let (exact, _) = webp(&background, false, None).unwrap();
        let (preview, jpeg) = webp(&background, true, Some(exact)).unwrap();
        assert!(exact.colors(Wallpaper::default()).is_some());
        assert_eq!(
            preview.colors(Wallpaper::default()),
            exact.colors(Wallpaper::default())
        );
        assert!(jpeg.starts_with(&[0xff, 0xd8]) && jpeg.ends_with(&[0xff, 0xd9]));
    }

    #[test]
    fn decodes_real_frames_and_falls_back_to_keyboard_then_accent() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path();
        fs::create_dir(dir.join("theme")).unwrap();
        fs::write(dir.join("theme/keyboard.rgb"), "ff00ff\n").unwrap();
        fs::write(dir.join("theme/colors.toml"), "accent = '#ff8000' # test").unwrap();
        let background = dir.join("background");
        fs::write(&background, b"P6\n1 1\n255\n\x00\xff\x00").unwrap();
        assert_eq!(
            automatic(
                dir,
                Mode::Wallpaper,
                Wallpaper {
                    algorithm: Algorithm::Vibrant,
                    ..Default::default()
                }
            ),
            Some((Mode::Wallpaper, Color([0, 255, 0])))
        );
        fs::write(background, b"broken image").unwrap();
        assert_eq!(
            automatic(
                dir,
                Mode::Wallpaper,
                Wallpaper {
                    algorithm: Algorithm::Vibrant,
                    ..Default::default()
                }
            ),
            Some((Mode::Theme, Color([255, 0, 255])))
        );
        fs::write(dir.join("theme/keyboard.rgb"), "#000000").unwrap();
        assert_eq!(theme_color(dir), Some(Color([255, 128, 0])));
    }
}

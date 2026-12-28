//! Local time rules evaluated on events, not by polling the clock.
use crate::{Level, Profile, policy::Document};
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Period {
    pub start: u16,
    pub end: u16,
    pub days: u8,
    pub name: String,
}

impl Period {
    pub fn valid(&self) -> bool {
        self.start < 1440 && self.end < 1440 && self.start != self.end && self.days <= 2
    }
    fn matches(&self, minute: u16, weekday: i32) -> bool {
        let overnight = self.start > self.end;
        let active = if overnight {
            minute >= self.start || minute < self.end
        } else {
            minute >= self.start && minute < self.end
        };
        if !active {
            return false;
        }
        let day = (weekday + 7 - i32::from(overnight && minute < self.end)) % 7;
        self.days == 0 || (self.days == 2) == matches!(day, 0 | 6)
    }
}

fn clock() -> libc::tm {
    // SAFETY: localtime_r stores the local calendar in caller-owned memory.
    unsafe {
        let now = libc::time(std::ptr::null_mut());
        let mut tm = std::mem::zeroed();
        libc::localtime_r(&now, &mut tm);
        tm
    }
}

// NOAA fractional-year approximation. Polar days use the manual fallback.
fn solar(day: i32, offset: i64, lat: i16, lon: i16) -> Option<(u16, u16)> {
    let g = 2. * PI / 365. * day as f64;
    let eq = 229.18
        * (0.000075 + 0.001868 * g.cos()
            - 0.032077 * g.sin()
            - 0.014615 * (2. * g).cos()
            - 0.040849 * (2. * g).sin());
    let dec = 0.006918 - 0.399912 * g.cos() + 0.070257 * g.sin() - 0.006758 * (2. * g).cos()
        + 0.000907 * (2. * g).sin()
        - 0.002697 * (3. * g).cos()
        + 0.00148 * (3. * g).sin();
    let phi = (lat as f64 / 10.).to_radians();
    let hour = (90.833_f64.to_radians().cos() / (phi.cos() * dec.cos()) - phi.tan() * dec.tan())
        .acos()
        .to_degrees()
        * 4.;
    if !hour.is_finite() {
        return None;
    }
    let noon = 720. - lon as f64 * 0.4 - eq + offset as f64 / 60.;
    let minute = |n: f64| n.round().rem_euclid(1440.) as u16;
    let (a, b) = (minute(noon + hour), minute(noon - hour));
    (a != b).then_some((a, b))
}

fn panel() -> Option<Level> {
    let read = |file: &str| {
        std::fs::read_to_string(format!("/sys/class/backlight/intel_backlight/{file}"))
            .ok()?
            .trim()
            .parse::<u64>()
            .ok()
    };
    let max = read("max_brightness")?;
    let v = read("brightness")?;
    Some(Level(
        ((v * 100 + max / 2).checked_div(max)?).clamp(1, 100) as u8
    ))
}

impl Document {
    fn boundaries(&self, t: &libc::tm) -> (u16, u16) {
        let a = self.lighting.automation;
        if a.night
            && a.solar
            && let Some(times) = solar(t.tm_yday, t.tm_gmtoff, a.latitude, a.longitude)
        {
            return times;
        }
        (a.start, a.end)
    }
    pub(crate) fn scheduled(&mut self) {
        let mut a = self.lighting.automation;
        if !a.night && self.library.periods.is_empty() {
            let state = &mut self.lighting.state;
            state.panel = if a.panel { panel() } else { None };
            state.night = false;
            state.depth = 0;
            state.scheduled = None;
            return;
        }
        let t = clock();
        let m = (t.tm_hour * 60 + t.tm_min) as u16;
        (a.start, a.end) = self.boundaries(&t);
        let state = &mut self.lighting.state;
        state.panel = if a.panel { panel() } else { None };
        state.night = a.at_night(m);
        state.depth = if state.night && a.twilight > 0 {
            let distance = ((1440 + m - a.start) % 1440).min((1440 + a.end - m) % 1440);
            ((distance.min(u16::from(a.twilight)) * 100) / u16::from(a.twilight)) as u8
        } else {
            0
        };
        state.scheduled = self
            .library
            .periods
            .iter()
            .find(|p| p.matches(m, t.tm_wday))
            .and_then(|p| self.library.profiles.get(&p.name))
            .map(|p| Profile {
                color: p.manual,
                brightness: p.brightness,
            });
    }
}

pub fn seconds_until_boundary() -> i32 {
    let Ok(d) = Document::read() else {
        return 60;
    };
    let t = clock();
    let m = (t.tm_hour * 60 + t.tm_min) as u16;
    let mut next = 1440 - m;
    let mut add = |at: u16| {
        let diff = (1440 + at - m) % 1440;
        if diff != 0 {
            next = next.min(diff);
        }
    };
    for p in &d.library.periods {
        add(p.start);
        add(p.end);
    }
    let a = d.lighting.automation;
    if a.night {
        let (start, end) = d.boundaries(&t);
        add(start);
        add(end);
        for i in 1..=u16::from(a.twilight) {
            add((start + i) % 1440);
            add((1440 + end - i) % 1440);
        }
    }
    (60 * i32::from(next) - t.tm_sec).max(1)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn friday_night_includes_saturday_morning() {
        let p = Period {
            start: 1320,
            end: 360,
            days: 1,
            name: String::new(),
        };
        assert!(p.matches(30, 6));
        assert!(!p.matches(360, 6));
        assert!(!p.matches(30, 1));
    }
    #[test]
    fn astronomical_limits() {
        let (set, rise) = solar(79, 0, 0, 0).unwrap();
        assert!((1070..1100).contains(&set) && (350..380).contains(&rise));
        assert!(solar(172, 0, 890, 0).is_none());
    }
}

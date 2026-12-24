use crate::{Level, Profile, Settings};
use serde::{Deserialize, Serialize};
use std::fs;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tier {
    #[default]
    Manual,
    Ac,
    Battery,
    Low,
    Critical,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CriticalAction {
    Off,
    Dim,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Low {
    pub enabled: bool,
    pub threshold: u8,
    pub brightness: Level,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Critical {
    pub enabled: bool,
    pub threshold: u8,
    pub action: CriticalAction,
    pub brightness: Level,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Power {
    pub enabled: bool,
    pub ac_brightness: Level,
    pub battery_brightness: Level,
    pub low: Low,
    pub critical: Critical,
}

impl Default for Power {
    fn default() -> Self {
        Self {
            enabled: false,
            ac_brightness: Level::FULL,
            battery_brightness: Level(60),
            low: Low {
                enabled: true,
                threshold: 30,
                brightness: Level(30),
            },
            critical: Critical {
                enabled: true,
                threshold: 15,
                action: CriticalAction::Off,
                brightness: Level(10),
            },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Supply {
    pub ac: bool,
    pub percent: u8,
}

impl Supply {
    // UPower signals wake us; read the actual Acer sensors together, including
    // when the battery is at the charge limit and reports "not charging".
    pub fn read() -> Option<Self> {
        let ac = match fs::read_to_string("/sys/class/power_supply/AC/online")
            .ok()?
            .trim()
        {
            "1" => true,
            "0" => false,
            _ => return None,
        };
        let percent = fs::read_to_string("/sys/class/power_supply/BAT0/capacity")
            .ok()?
            .trim()
            .parse()
            .ok()?;
        (percent <= 100).then_some(Self { ac, percent })
    }
}

impl Power {
    pub fn valid(self) -> bool {
        (5..=90).contains(&self.low.threshold)
            && (1..=50).contains(&self.critical.threshold)
            && (!self.low.enabled
                || !self.critical.enabled
                || self.critical.threshold < self.low.threshold)
    }

    pub fn select(self, supply: Option<Supply>, previous: Tier) -> Tier {
        if !self.enabled {
            return Tier::Manual;
        }
        let Some(supply) = supply else {
            return previous;
        };
        if supply.ac {
            return Tier::Ac;
        }
        let active = |threshold: u8, latched: bool| {
            supply.percent <= threshold || (latched && supply.percent < threshold + 3)
        };
        if self.critical.enabled && active(self.critical.threshold, previous == Tier::Critical) {
            Tier::Critical
        } else if self.low.enabled
            && active(
                self.low.threshold,
                matches!(previous, Tier::Low | Tier::Critical),
            )
        {
            Tier::Low
        } else {
            Tier::Battery
        }
    }
}

impl Settings {
    pub fn effective(self) -> Option<Profile> {
        if !self.enabled {
            return None;
        }
        let brightness = match self.active_power {
            Tier::Manual => self.profile.brightness,
            Tier::Ac => self.power.ac_brightness,
            Tier::Battery => self.power.battery_brightness,
            Tier::Low => self.power.low.brightness,
            Tier::Critical => match self.power.critical.action {
                CriticalAction::Off => return None,
                CriticalAction::Dim => self.power.critical.brightness,
            },
        };
        self.constrained(brightness)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn battery_crossings_have_hysteresis_and_plugging_in_always_wins() {
        use Tier::*;
        let power = Power {
            enabled: true,
            ..Power::default()
        };
        let mut tier = Ac;
        for (percent, expected) in [
            (85, Battery),
            (30, Low),
            (31, Low),
            (33, Battery),
            (14, Critical),
            (17, Critical),
            (18, Low),
            (15, Critical),
        ] {
            tier = power.select(Some(Supply { ac: false, percent }), tier);
            assert_eq!(tier, expected);
        }
        assert_eq!(power.select(None, tier), Critical);
        assert_eq!(
            power.select(
                Some(Supply {
                    ac: true,
                    percent: 5
                }),
                tier
            ),
            Ac
        );
    }

    #[test]
    fn power_policy_never_changes_user_preferences() {
        let mut s = Settings {
            active_power: Tier::Critical,
            ..Settings::default()
        };
        s.profile.brightness = Level(75);
        s.power.enabled = true;
        assert_eq!(s.effective(), None);
        s.power.critical.action = CriticalAction::Dim;
        assert_eq!(s.effective().unwrap().brightness, Level(10));
        s.enabled = false;
        s.active_power = Tier::Ac;
        assert_eq!(s.effective(), None);
        s.enabled = true;
        s.power.enabled = false;
        s.active_power = s.power.select(None, Tier::Ac);
        assert_eq!(s.effective().unwrap().brightness, Level(75));
    }
}

use crate::{
    Failure, Level, Settings,
    palette::Algorithm,
    power::{CriticalAction, Power},
    transition::{Easing, Transition},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Effect(bool),
    Pattern(crate::effects::Pattern),
    Algorithm(Algorithm),
    Smooth(bool),
    FadeIn(bool),
    FadeOut(bool),
    Shared(bool),
    InMs(u16),
    OutMs(u16),
    Duration(u16),
    Easing(Easing),
    ResetTransition,
    Manage(bool),
    Ac(Level),
    Battery(Level),
    Low(bool),
    LowRule(u8, Level),
    Critical(bool),
    CriticalRule(u8, Option<Level>),
    ResetPower,
}

fn toggle(s: &str) -> Result<bool, Failure> {
    match s {
        "on" => Ok(true),
        "off" => Ok(false),
        _ => Err(Failure::InvalidInput),
    }
}

impl Change {
    pub fn parse(args: &[&str]) -> Result<Self, Failure> {
        let percent = |s: &str| Level::parse(s.strip_suffix('%').unwrap_or(s));
        match args {
            ["effect", s @ ("on" | "off")] => Ok(Self::Effect(toggle(s)?)),
            ["effect", name] => Ok(Self::Pattern(
                serde_json::from_value(serde_json::Value::String((*name).into()))
                    .map_err(|_| Failure::InvalidInput)?,
            )),
            ["algorithm", name] => Ok(Self::Algorithm(Algorithm::parse(name)?)),
            ["transition", "in", s] => Ok(Self::FadeIn(toggle(s)?)),
            ["transition", "out", s] => Ok(Self::FadeOut(toggle(s)?)),
            ["transition", "shared", s] => Ok(Self::Shared(toggle(s)?)),
            ["transition", "in-ms", n] => {
                Ok(Self::InMs(n.parse().map_err(|_| Failure::InvalidInput)?))
            }
            ["transition", "out-ms", n] => {
                Ok(Self::OutMs(n.parse().map_err(|_| Failure::InvalidInput)?))
            }
            ["transition", "duration", n] => Ok(Self::Duration(
                n.parse().map_err(|_| Failure::InvalidInput)?,
            )),
            ["transition", "easing", curve] => Ok(Self::Easing(Easing::parse(curve)?)),
            ["transition", "reset"] => Ok(Self::ResetTransition),
            ["transition", s] => Ok(Self::Smooth(toggle(s)?)),
            ["power", "reset"] => Ok(Self::ResetPower),
            ["power", s] => Ok(Self::Manage(toggle(s)?)),
            ["power", "ac", level] => Ok(Self::Ac(percent(level)?)),
            ["power", "battery", level] => Ok(Self::Battery(percent(level)?)),
            ["power", "low", s] => Ok(Self::Low(toggle(s)?)),
            ["power", "low", threshold, level] => {
                Ok(Self::LowRule(percent(threshold)?.get(), percent(level)?))
            }
            ["power", "critical", s] => Ok(Self::Critical(toggle(s)?)),
            ["power", "critical", threshold, action] => Ok(Self::CriticalRule(
                percent(threshold)?.get(),
                if *action == "off" {
                    None
                } else {
                    Some(percent(action)?)
                },
            )),
            _ => Err(Failure::InvalidInput),
        }
    }

    pub fn update(self, s: &mut Settings) {
        match self {
            Self::Effect(enabled) => s.effect.enabled = enabled,
            Self::Pattern(pattern) => {
                s.effect.pattern = pattern;
                s.effect.enabled = true;
            }
            Self::Algorithm(a) => s.wallpaper.algorithm = a,
            Self::FadeIn(v) => s.transition.fade_in = v,
            Self::FadeOut(v) => s.transition.fade_out = v,
            Self::Shared(v) => s.transition.shared = v,
            Self::InMs(v) => s.transition.in_ms = v,
            Self::OutMs(v) => s.transition.out_ms = v,
            Self::Smooth(v) => s.transition.enabled = v,
            Self::Duration(v) => s.transition.duration_ms = v,
            Self::Easing(v) => s.transition.easing = v,
            Self::ResetTransition => s.transition = Transition::default(),
            Self::Manage(v) => s.power.enabled = v,
            Self::Ac(v) => s.power.ac_brightness = v,
            Self::Battery(v) => s.power.battery_brightness = v,
            Self::Low(v) => s.power.low.enabled = v,
            Self::LowRule(t, b) => {
                s.power.low.threshold = t;
                s.power.low.brightness = b;
            }
            Self::Critical(v) => s.power.critical.enabled = v,
            Self::CriticalRule(t, b) => {
                s.power.critical.threshold = t;
                s.power.critical.action = match b {
                    Some(level) => {
                        s.power.critical.brightness = level;
                        CriticalAction::Dim
                    }
                    None => CriticalAction::Off,
                };
            }
            Self::ResetPower => s.power = Power::default(),
        }
    }
}

//! Build a finite single-zone RGB cycle once. The helper owns timing; neither
//! Qt nor the profile/cache layer participates in frame delivery.
use crate::{Color, Failure, Level, Settings, palette, power::Supply, transition::Easing};
use serde::{Deserialize, Serialize};

mod session;
pub(crate) use session::handoff;
pub use session::{failed, listen};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Pattern {
    #[default]
    Breathing,
    Gradient,
    Rainbow,
    Wallpaper,
    Aurora,
    Sunset,
    Ocean,
    Candle,
    Cyberpunk,
    Sakura,
    Forest,
    Arctic,
    Neon,
    Lava,
    Space,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "Vec<Color>", into = "Vec<Color>")]
pub struct Stops([Color; 10], u8);

impl TryFrom<Vec<Color>> for Stops {
    type Error = Failure;
    fn try_from(colors: Vec<Color>) -> Result<Self, Failure> {
        if !(2..=10).contains(&colors.len()) || colors.iter().all(|c| *c == colors[0]) {
            return Err(Failure::InvalidInput);
        }
        let mut stops = [Color::DEFAULT; 10];
        stops[..colors.len()].copy_from_slice(&colors);
        Ok(Self(stops, colors.len() as u8))
    }
}

impl From<Stops> for Vec<Color> {
    fn from(s: Stops) -> Self {
        s.0[..s.1 as usize].to_vec()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Rate {
    Eco,
    #[default]
    Adaptive,
    Smooth,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Effect {
    pub reverse: bool,
    pub bounce: bool,
    pub weights: [u8; 10],
    pub conserve: bool,
    pub enabled: bool,
    pub pattern: Pattern,
    pub seconds: u8,
    pub minimum: Level,
    pub maximum: Level,
    pub battery: bool,
    pub rate: Rate,
    pub colors: Stops,
}

impl Default for Effect {
    fn default() -> Self {
        Self {
            reverse: false,
            bounce: false,
            weights: [1; 10],
            conserve: true,
            enabled: false,
            pattern: Pattern::Breathing,
            seconds: 12,
            minimum: Level(15),
            maximum: Level::FULL,
            battery: false,
            rate: Rate::Adaptive,
            colors: {
                let mut colors = [Color::DEFAULT; 10];
                colors[1] = Color([0, 180, 255]);
                Stops(colors, 2)
            },
        }
    }
}

impl Effect {
    pub(crate) fn is_default(&self) -> bool {
        *self == Self::default()
    }

    pub fn valid(self) -> bool {
        (5..=120).contains(&self.seconds)
            && self.minimum.0 < self.maximum.0
            && self.weights.iter().all(|v| (1..=10).contains(v))
    }

    pub fn allowed(self, supply: Option<Supply>, critical: u8) -> bool {
        supply.is_some_and(|s| s.ac || self.battery && s.percent > critical)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Program {
    #[serde(default)]
    pub from: Option<Color>,
    pub base: Color,
    pub colors: Vec<Color>,
    seconds: u8,
    rate: Rate,
    linear: bool,
    #[serde(default)]
    weights: Option<[u8; 10]>,
    #[serde(default)]
    reverse: bool,
    #[serde(default)]
    bounce: bool,
}

impl Settings {
    pub(crate) fn program(self, supply: Option<Supply>) -> Option<Program> {
        let mut effect = self.effect;
        if !effect.enabled
            || self.state.effect_paused
            || self.state.idle != 0
            || self.active_power == crate::Tier::Critical
            || !effect.allowed(supply, self.power.critical.threshold)
        {
            return None;
        }
        self.effective()?;
        if effect.conserve && supply.is_some_and(|s| !s.ac) {
            if self.active_power == crate::Tier::Low
                || supply.is_some_and(|s| s.percent <= self.power.low.threshold)
            {
                return None;
            }
            effect.rate = Rate::Eco;
        }
        let wallpaper = if effect.pattern == Pattern::Wallpaper {
            let path = palette::current_dir()?.join("background");
            palette::analysis(&path, false, false)?
                .0
                .gradient(self.wallpaper)
        } else {
            Vec::new()
        };
        self.effect_preview(effect, wallpaper)
    }

    // Both the on-screen simulator and hardware use the same color correction,
    // brightness limits, preset definitions and interpolation.
    pub fn effect_preview(self, effect: Effect, wallpaper: Vec<Color>) -> Option<Program> {
        if !effect.valid() {
            return None;
        }
        let profile = self.effective().unwrap_or(crate::Profile {
            color: self.output_color(),
            brightness: self.profile.brightness,
        });
        let limit = Level(profile.brightness.0.min(effect.maximum.0));
        let correct = |color| {
            self.correction
                .tint(color, effect.pattern == Pattern::Wallpaper, self.warmth())
        };
        let mut colors: Vec<Color> = match effect.pattern {
            Pattern::Breathing => vec![
                Color(profile.color.scaled(limit)),
                Color(profile.color.scaled(Level(effect.minimum.0.min(limit.0)))),
            ],
            other => {
                let raw: Vec<Color> = match other {
                    Pattern::Cyberpunk => vec![
                        Color([255, 0, 139]),
                        Color([87, 15, 255]),
                        Color([0, 244, 255]),
                    ],
                    Pattern::Sakura => vec![
                        Color([251, 107, 159]),
                        Color([255, 207, 208]),
                        Color([203, 131, 244]),
                    ],
                    Pattern::Forest => vec![
                        Color([23, 116, 76]),
                        Color([150, 223, 60]),
                        Color([14, 180, 118]),
                    ],
                    Pattern::Arctic => vec![
                        Color([128, 225, 255]),
                        Color([211, 242, 255]),
                        Color([66, 123, 246]),
                    ],
                    Pattern::Neon => vec![
                        Color([162, 255, 0]),
                        Color([0, 241, 207]),
                        Color([231, 0, 255]),
                    ],
                    Pattern::Lava => vec![
                        Color([180, 12, 8]),
                        Color([255, 78, 0]),
                        Color([255, 191, 0]),
                    ],
                    Pattern::Space => vec![
                        Color([47, 25, 139]),
                        Color([123, 30, 201]),
                        Color([27, 94, 233]),
                    ],
                    Pattern::Gradient => effect.colors.into(),
                    Pattern::Wallpaper => wallpaper,
                    Pattern::Rainbow => vec![
                        [255, 0, 0],
                        [255, 255, 0],
                        [0, 255, 0],
                        [0, 255, 255],
                        [0, 0, 255],
                        [255, 0, 255],
                    ]
                    .into_iter()
                    .map(Color)
                    .collect(),
                    Pattern::Aurora => vec![
                        Color([45, 255, 165]),
                        Color([0, 155, 255]),
                        Color([137, 68, 255]),
                        Color([28, 95, 239]),
                    ],
                    Pattern::Sunset => vec![
                        Color([255, 159, 40]),
                        Color([255, 74, 67]),
                        Color([229, 68, 153]),
                        Color([128, 65, 215]),
                    ],
                    Pattern::Ocean => vec![
                        Color([10, 43, 177]),
                        Color([0, 146, 255]),
                        Color([30, 245, 222]),
                        Color([12, 90, 221]),
                    ],
                    Pattern::Candle => [100, 77, 93, 65, 85, 80, 98, 70, 95, 88]
                        .map(|n| Color(Color([255, 117, 25]).scaled(Level(n))))
                        .to_vec(),
                    Pattern::Breathing => unreachable!(),
                };
                raw.into_iter()
                    .map(|c| Color(correct(c).scaled(limit)))
                    .collect()
            }
        };
        // Gradient weights refer to original stop indices, including repeated
        // stops. Coalesce only when the entire cycle is one output color.
        if effect.pattern != Pattern::Gradient || colors.windows(2).all(|c| c[0] == c[1]) {
            colors.dedup();
            if colors.len() > 1 && colors.first() == colors.last() {
                colors.pop();
            }
        }
        (!colors.is_empty()).then_some(Program {
            from: None,
            base: profile.output(),
            colors,
            seconds: effect.seconds,
            rate: effect.rate,
            linear: effect.pattern == Pattern::Rainbow,
            weights: (effect.pattern == Pattern::Gradient).then_some(effect.weights),
            reverse: effect.reverse,
            bounce: effect.bounce,
        })
    }
}

impl Program {
    pub fn valid(&self) -> bool {
        (5..=120).contains(&self.seconds)
            && (1..=10).contains(&self.colors.len())
            && self
                .weights
                .is_none_or(|w| w.iter().all(|v| (1..=10).contains(v)))
    }

    pub fn eco(&self) -> bool {
        self.rate == Rate::Eco
    }
    pub fn significant(&self, a: Color, b: Color) -> bool {
        let threshold = match self.rate {
            Rate::Smooth => 1,
            Rate::Adaptive => 2,
            Rate::Eco => 4,
        };
        a.0.iter().zip(b.0).any(|(x, y)| x.abs_diff(y) >= threshold)
    }

    pub fn frame_count(&self) -> usize {
        let fps = match self.rate {
            Rate::Eco => 2,
            Rate::Smooth => 20,
            Rate::Adaptive if self.seconds as usize >= 10 * self.colors.len() => 5,
            Rate::Adaptive => 10,
        };
        usize::from(self.seconds) * fps
    }

    pub fn cycle(&self) -> Vec<Color> {
        (0..self.frame_count()).map(|i| self.frame(i)).collect()
    }

    // The GUI needs just the displayed sample. The hardware helper still
    // builds its bounded cycle once, outside the real-time loop.
    pub fn frame(&self, index: usize) -> Color {
        let count = self.frame_count();
        let i = index % count;
        let curve = if self.linear {
            Easing::Linear
        } else {
            Easing::EaseInOut
        };
        let weights = self.weights.unwrap_or([1; 10]);
        let bounce = self.bounce && self.colors.len() > 1;
        let segments = self.colors.len() - usize::from(bounce);
        let total: usize = weights[..segments].iter().map(|n| usize::from(*n)).sum();
        let i = if bounce { i.min(count - i) * 2 } else { i };
        let mut position = if self.reverse { count - i } else { i } * total;
        let mut index = 0;
        while index + 1 < segments && position >= count * usize::from(weights[index]) {
            position -= count * usize::from(weights[index]);
            index += 1;
        }
        let color = curve.interpolate(
            self.colors[index],
            self.colors[(index + 1) % self.colors.len()],
            position as f64 / (count * usize::from(weights[index])) as f64,
        );
        // At 1% brightness rounding between two different channels
        // must never briefly emit the firmware's all-zero frame.
        if color == Color::DARK {
            self.colors[index]
        } else {
            color
        }
    }

    pub fn duration_ms(&self) -> usize {
        usize::from(self.seconds) * 1000
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cycles_are_bounded_and_close_without_a_flash() {
        let s = Settings::default();
        for pattern in [
            Pattern::Breathing,
            Pattern::Gradient,
            Pattern::Rainbow,
            Pattern::Aurora,
            Pattern::Sunset,
            Pattern::Ocean,
            Pattern::Candle,
            Pattern::Cyberpunk,
            Pattern::Sakura,
            Pattern::Forest,
            Pattern::Arctic,
            Pattern::Neon,
            Pattern::Lava,
            Pattern::Space,
        ] {
            let p = s
                .effect_preview(
                    Effect {
                        pattern,
                        ..Default::default()
                    },
                    vec![],
                )
                .unwrap();
            let cycle = p.cycle();
            assert!(cycle.len() <= p.duration_ms() / 100);
            assert_eq!(cycle[0], p.colors[0]);
            assert!(!cycle.contains(&Color::DARK));
            for (a, b) in cycle.last().unwrap().0.iter().zip(cycle[0].0) {
                assert!(a.abs_diff(b) <= 16);
            }
        }
    }

    #[test]
    fn weighted_bounce_reaches_both_ends_and_respects_direction() {
        let mut p:Program=serde_json::from_str(r##"{"base":"#fcfcfc","colors":["#ff0000","#00ff00","#0000ff"],"seconds":8,"rate":"eco","linear":true,"weights":[3,1,1,1,1,1,1,1,1,1],"bounce":true}"##).unwrap();
        let frames = p.cycle();
        assert_eq!(frames.len(), 16);
        assert_eq!(frames[6], p.colors[1]);
        assert_eq!(frames[8], p.colors[2]);
        assert_eq!(frames[10], p.colors[1]);
        p.reverse = true;
        assert_eq!(p.cycle()[0], p.colors[2]);
        p.weights.as_mut().unwrap()[0] = 0;
        assert!(!p.valid());
    }

    #[test]
    fn battery_idle_off_and_night_limits_win() {
        let mut s = Settings::default();
        s.effect.enabled = true;
        let ac = Some(Supply {
            ac: true,
            percent: 10,
        });
        let battery = Some(Supply {
            ac: false,
            percent: 80,
        });
        assert!(s.program(None).is_none() && s.program(battery).is_none());
        s.effect.battery = true;
        assert!(s.program(battery).is_some());
        assert!(
            s.program(Some(Supply {
                ac: false,
                percent: 10
            }))
            .is_none()
        );
        s.state.night = true;
        assert!(
            s.program(ac)
                .unwrap()
                .cycle()
                .iter()
                .all(|c| c.0.iter().all(|v| *v <= 51))
        );
        s.state.effect_paused = true;
        assert!(s.program(ac).is_none());
        s.state.effect_paused = false;
        s.enabled = false;
        assert!(s.program(ac).is_none());
    }
}

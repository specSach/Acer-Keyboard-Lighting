use crate::{Color, Failure};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Easing {
    Linear,
    #[default]
    EaseInOut,
    EaseOut,
}

impl Easing {
    pub fn parse(name: &str) -> Result<Self, Failure> {
        match name {
            "linear" => Ok(Self::Linear),
            "ease-in-out" => Ok(Self::EaseInOut),
            "ease-out" => Ok(Self::EaseOut),
            _ => Err(Failure::InvalidInput),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Linear => "linear",
            Self::EaseInOut => "ease-in-out",
            Self::EaseOut => "ease-out",
        }
    }

    pub fn interpolate(self, from: Color, to: Color, progress: f64) -> Color {
        let t = progress.clamp(0.0, 1.0);
        let t = match self {
            Self::Linear => t,
            Self::EaseInOut => t * t * (3.0 - 2.0 * t),
            Self::EaseOut => 1.0 - (1.0 - t).powi(3),
        };
        let rgb = std::array::from_fn(|i| {
            (from.0[i] as f64 * (1.0 - t) + to.0[i] as f64 * t).round() as u8
        });
        Color(rgb)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Transition {
    pub fade_in: bool,
    pub fade_out: bool,
    pub shared: bool,
    pub in_ms: u16,
    pub out_ms: u16,
    pub enabled: bool,
    pub duration_ms: u16,
    pub easing: Easing,
}

impl Default for Transition {
    fn default() -> Self {
        Self {
            enabled: true,
            fade_in: true,
            fade_out: true,
            shared: true,
            in_ms: 800,
            out_ms: 800,
            duration_ms: 1000,
            easing: Easing::default(),
        }
    }
}

impl Transition {
    pub fn valid(self) -> bool {
        [self.duration_ms, self.in_ms, self.out_ms]
            .into_iter()
            .all(|ms| (300..=3000).contains(&ms))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_curves_reach_exact_endpoints_without_overshooting() {
        for curve in [Easing::Linear, Easing::EaseInOut, Easing::EaseOut] {
            let a = Color([255, 7, 0]);
            let b = Color([0, 7, 255]);
            let mut last = a;
            for step in 0..=100 {
                let c = curve.interpolate(a, b, step as f64 / 100.0);
                assert!(c.0[0] <= last.0[0] && c.0[2] >= last.0[2]);
                assert_eq!(c.0[1], 7);
                assert_eq!(curve.interpolate(a, a, step as f64 / 100.0), a);
                last = c;
            }
            assert_eq!(last, b);
        }
    }
}

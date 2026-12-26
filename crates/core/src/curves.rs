//! Animation curve evaluation, custom cubic Béziers (`animation.beziers`), custom springs
//! (`animation.springs`), and curve usage lookup for UI-014.

use std::collections::BTreeMap;
use std::f64::consts::PI;

use toml::{Table, Value};

use crate::schema::Schema;
use crate::value;

/// Default control points for a newly created custom Bézier curve (`ease`).
pub const DEFAULT_BEZIER: [f64; 4] = [0.25, 0.1, 0.25, 1.0];

/// Default parameters for a newly created custom spring.
pub const DEFAULT_SPRING: Spring = Spring {
    stiffness: 300.0,
    damping: 0.8,
};

/// Parameters of a damped harmonic oscillator spring (`animation.springs.<name>`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spring {
    pub stiffness: f64,
    pub damping: f64,
}

impl Spring {
    /// Clamps `stiffness` and `damping` to the schema's bounds (when present).
    pub fn clamped(self, schema: &Schema) -> Self {
        let clamp = |path: &str, v: f64, fallback_min: f64, fallback_max: f64| {
            let opt = schema.option(path);
            let min = opt.and_then(|o| o.min).unwrap_or(fallback_min);
            let max = opt.and_then(|o| o.max).unwrap_or(fallback_max);
            // Not `clamp`, which panics if a newer limit is beyond the other one's fallback.
            v.min(max).max(min)
        };
        Self {
            stiffness: clamp(
                "animation.springs.<name>.stiffness",
                self.stiffness,
                1.0,
                10000.0,
            ),
            damping: clamp("animation.springs.<name>.damping", self.damping, 0.01, 5.0),
        }
    }

    /// Evaluates displacement `y(t)` at time `t >= 0` (seconds) from `0` toward `1` with zero
    /// initial velocity and unit mass.
    pub fn eval(self, t: f64) -> f64 {
        if t <= 0.0 {
            return 0.0;
        }
        let k = self.stiffness.max(1e-6);
        let zeta = self.damping.max(1e-6);
        let w0 = k.sqrt();
        if (zeta - 1.0).abs() < 1e-6 {
            // Critically damped
            let e = (-w0 * t).exp();
            1.0 - e * (1.0 + w0 * t)
        } else if zeta < 1.0 {
            // Underdamped
            let wd = w0 * (1.0 - zeta * zeta).sqrt();
            let decay = (-zeta * w0 * t).exp();
            1.0 - decay * ((wd * t).cos() + (zeta * w0 / wd) * (wd * t).sin())
        } else {
            // Overdamped
            let s = (zeta * zeta - 1.0).sqrt();
            let r1 = -w0 * (zeta - s);
            let r2 = -w0 * (zeta + s);
            1.0 - (r2 * (r1 * t).exp() - r1 * (r2 * t).exp()) / (r2 - r1)
        }
    }

    /// How long Umbriel runs this spring, in seconds: until the energy left in it is negligible,
    /// and at most ten seconds.
    pub fn display_duration(self) -> f64 {
        const SETTLED: f64 = 1e-4;
        const LONGEST: f64 = 10.0;
        let w0 = self.stiffness.max(1e-6).sqrt();
        let remaining = |t: f64| {
            let step = 1e-4 / w0;
            let velocity = (self.eval(t + step) - self.eval(t - step)) / (2.0 * step);
            (1.0 - self.eval(t)).hypot(velocity / w0)
        };
        let mut settled = (1.0 / w0).min(LONGEST);
        while settled < LONGEST && remaining(settled) > SETTLED {
            settled = (settled * 2.0).min(LONGEST);
        }
        if remaining(settled) > SETTLED {
            return LONGEST;
        }
        let mut unsettled = 0.0;
        for _ in 0..30 {
            let middle = 0.5 * (unsettled + settled);
            if remaining(middle) > SETTLED {
                unsettled = middle;
            } else {
                settled = middle;
            }
        }
        settled
    }

    /// Points needed to draw every swing of this spring over `duration` seconds.
    fn sample_steps(self, duration: f64) -> usize {
        let swing = (1.0 - self.damping * self.damping).max(0.0).sqrt();
        let cycles = self.stiffness.max(0.0).sqrt() * swing * duration / (2.0 * PI);
        (cycles * 16.0).ceil() as usize
    }
}

/// A resolved animation curve that can be sampled for graphing.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Curve {
    Bezier([f64; 4]),
    Spring(Spring),
    Easing(Easing),
}

/// Built-in analytic easing functions that are not single cubic Béziers or springs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Easing {
    InQuad,
    OutQuad,
    InOutQuad,
    InCubic,
    OutCubic,
    InOutCubic,
    InQuart,
    OutQuart,
    InOutQuart,
    InQuint,
    OutQuint,
    InOutQuint,
    InSine,
    OutSine,
    InOutSine,
    InExpo,
    OutExpo,
    InOutExpo,
    InCirc,
    OutCirc,
    InOutCirc,
    InBack,
    OutBack,
    InOutBack,
    InElastic,
    OutElastic,
    InOutElastic,
    InBounce,
    OutBounce,
    InOutBounce,
}

impl Easing {
    pub fn eval(self, t: f64) -> f64 {
        let t = t.clamp(0.0, 1.0);
        const C1: f64 = 1.70158;
        const C2: f64 = C1 * 1.525 + 1.0;
        const C3: f64 = C1 + 1.0;
        const C4: f64 = (2.0 * PI) / 3.0;
        const C5: f64 = (2.0 * PI) / 4.5;

        match self {
            Self::InQuad => t * t,
            Self::OutQuad => 1.0 - (1.0 - t) * (1.0 - t),
            Self::InOutQuad => {
                if t < 0.5 {
                    2.0 * t * t
                } else {
                    1.0 - (-2.0 * t + 2.0).powi(2) / 2.0
                }
            }
            Self::InCubic => t.powi(3),
            Self::OutCubic => 1.0 - (1.0 - t).powi(3),
            Self::InOutCubic => {
                if t < 0.5 {
                    4.0 * t.powi(3)
                } else {
                    1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
                }
            }
            Self::InQuart => t.powi(4),
            Self::OutQuart => 1.0 - (1.0 - t).powi(4),
            Self::InOutQuart => {
                if t < 0.5 {
                    8.0 * t.powi(4)
                } else {
                    1.0 - (-2.0 * t + 2.0).powi(4) / 2.0
                }
            }
            Self::InQuint => t.powi(5),
            Self::OutQuint => 1.0 - (1.0 - t).powi(5),
            Self::InOutQuint => {
                if t < 0.5 {
                    16.0 * t.powi(5)
                } else {
                    1.0 - (-2.0 * t + 2.0).powi(5) / 2.0
                }
            }
            Self::InSine => 1.0 - (t * PI / 2.0).cos(),
            Self::OutSine => (t * PI / 2.0).sin(),
            Self::InOutSine => -((PI * t).cos() - 1.0) / 2.0,
            Self::InExpo => {
                if t == 0.0 {
                    0.0
                } else {
                    2.0_f64.powf(10.0 * t - 10.0)
                }
            }
            Self::OutExpo => {
                if t == 1.0 {
                    1.0
                } else {
                    1.0 - 2.0_f64.powf(-10.0 * t)
                }
            }
            Self::InOutExpo => {
                if t == 0.0 {
                    0.0
                } else if t == 1.0 {
                    1.0
                } else if t < 0.5 {
                    2.0_f64.powf(20.0 * t - 10.0) / 2.0
                } else {
                    (2.0 - 2.0_f64.powf(-20.0 * t + 10.0)) / 2.0
                }
            }
            Self::InCirc => 1.0 - (1.0 - t * t).max(0.0).sqrt(),
            Self::OutCirc => (1.0 - (t - 1.0).powi(2)).max(0.0).sqrt(),
            Self::InOutCirc => {
                if t < 0.5 {
                    (1.0 - (1.0 - (2.0 * t).powi(2)).max(0.0).sqrt()) / 2.0
                } else {
                    ((1.0 - (-2.0 * t + 2.0).powi(2)).max(0.0).sqrt() + 1.0) / 2.0
                }
            }
            Self::InBack => C3 * t.powi(3) - C1 * t * t,
            Self::OutBack => 1.0 + C3 * (t - 1.0).powi(3) + C1 * (t - 1.0).powi(2),
            Self::InOutBack => {
                if t < 0.5 {
                    ((2.0 * t).powi(2) * ((C2 + 1.0) * 2.0 * t - C2)) / 2.0
                } else {
                    ((2.0 * t - 2.0).powi(2) * ((C2 + 1.0) * (t * 2.0 - 2.0) + C2) + 2.0) / 2.0
                }
            }
            Self::InElastic => {
                if t == 0.0 {
                    0.0
                } else if t == 1.0 {
                    1.0
                } else {
                    -(2.0_f64.powf(10.0 * t - 10.0)) * ((t * 10.0 - 10.75) * C4).sin()
                }
            }
            Self::OutElastic => {
                if t == 0.0 {
                    0.0
                } else if t == 1.0 {
                    1.0
                } else {
                    2.0_f64.powf(-10.0 * t) * ((t * 10.0 - 0.75) * C4).sin() + 1.0
                }
            }
            Self::InOutElastic => {
                if t == 0.0 {
                    0.0
                } else if t == 1.0 {
                    1.0
                } else if t < 0.5 {
                    -(2.0_f64.powf(20.0 * t - 10.0) * ((20.0 * t - 11.125) * C5).sin()) / 2.0
                } else {
                    (2.0_f64.powf(-20.0 * t + 10.0) * ((20.0 * t - 11.125) * C5).sin()) / 2.0 + 1.0
                }
            }
            Self::InBounce => 1.0 - bounce_out(1.0 - t),
            Self::OutBounce => bounce_out(t),
            Self::InOutBounce => {
                if t < 0.5 {
                    (1.0 - bounce_out(1.0 - 2.0 * t)) / 2.0
                } else {
                    (1.0 + bounce_out(2.0 * t - 1.0)) / 2.0
                }
            }
        }
    }
}

fn bounce_out(mut t: f64) -> f64 {
    const N1: f64 = 7.5625;
    const D1: f64 = 2.75;
    if t < 1.0 / D1 {
        N1 * t * t
    } else if t < 2.0 / D1 {
        t -= 1.5 / D1;
        N1 * t * t + 0.75
    } else if t < 2.5 / D1 {
        t -= 2.25 / D1;
        N1 * t * t + 0.9375
    } else {
        t -= 2.625 / D1;
        N1 * t * t + 0.984375
    }
}

impl Curve {
    /// Samples at least `steps + 1` points `(x, y)` with `x` increasing from `0.0` to `1.0`.
    /// Springs that swing often get more, so that no swing is lost.
    pub fn sample(self, steps: usize) -> Vec<(f64, f64)> {
        let steps = steps.max(2);
        let mut points = Vec::with_capacity(steps + 1);
        match self {
            Self::Bezier([x1, y1, x2, y2]) => {
                for i in 0..=steps {
                    let u = i as f64 / steps as f64;
                    let inv = 1.0 - u;
                    let x = 3.0 * inv * inv * u * x1 + 3.0 * inv * u * u * x2 + u * u * u;
                    let y = 3.0 * inv * inv * u * y1 + 3.0 * inv * u * u * y2 + u * u * u;
                    points.push((x, y));
                }
            }
            Self::Spring(spring) => {
                let duration = spring.display_duration();
                let steps = steps.max(spring.sample_steps(duration));
                for i in 0..=steps {
                    let x = i as f64 / steps as f64;
                    let y = spring.eval(x * duration);
                    points.push((x, y));
                }
            }
            Self::Easing(easing) => {
                for i in 0..=steps {
                    let x = i as f64 / steps as f64;
                    points.push((x, easing.eval(x)));
                }
            }
        }
        points
    }
}

/// Whether a setting that says `reference` means the custom curve or spring called `name`.
/// Umbriel ignores the case of ASCII letters here, but not `-`, `_` or spaces, which it only
/// ignores in the names of its own curves.
pub fn same_name(reference: &str, name: &str) -> bool {
    reference.eq_ignore_ascii_case(name)
}

/// Active custom curves and springs (owned plus external, excluding deleted ones).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ActiveCurves {
    pub beziers: BTreeMap<String, [f64; 4]>,
    pub springs: BTreeMap<String, Spring>,
}

impl ActiveCurves {
    /// Reads active custom curves and springs from the current owned, saved, and effective
    /// configuration tables.
    pub fn read(owned: &Table, saved: &Table, effective: &Table) -> Self {
        let mut beziers = external_beziers(owned, saved, effective);
        beziers.extend(owned_beziers(owned));
        let mut springs = external_springs(owned, saved, effective);
        springs.extend(owned_springs(owned));
        Self { beziers, springs }
    }

    /// The custom curve or spring that `name` refers to, with its name as it was defined. Umbriel
    /// looks at the curves first.
    pub fn find(&self, name: &str) -> Option<(&str, Curve)> {
        let bezier = self.beziers.iter().find(|(own, _)| same_name(name, own));
        let spring = || self.springs.iter().find(|(own, _)| same_name(name, own));
        bezier
            .map(|(own, &pts)| (own.as_str(), Curve::Bezier(pts)))
            .or_else(|| spring().map(|(own, &spring)| (own.as_str(), Curve::Spring(spring))))
    }

    /// The custom curve or spring that `name` refers to.
    pub fn custom(&self, name: &str) -> Option<Curve> {
        self.find(name).map(|(_, curve)| curve)
    }

    /// Resolves a curve name or inline expression against these custom curves and Umbriel's
    /// built-in curves.
    pub fn resolve(&self, name: &str) -> Option<Curve> {
        self.custom(name)
            .or_else(|| resolve_builtin(name))
            .or_else(|| parse_inline(name.trim()))
    }
}

/// Parses inline curve syntax accepted by Umbriel 1.1.0:
/// - `"x1,y1,x2,y2"` with `x1, x2` in `[0, 1]`
/// - `"spring:damping,stiffness"` with positive finite parameters
pub fn parse_inline(text: &str) -> Option<Curve> {
    if let Some(rest) = text.strip_prefix("spring:") {
        let (d, k) = rest.split_once(',')?;
        let damping: f64 = d.trim().parse().ok()?;
        let stiffness: f64 = k.trim().parse().ok()?;
        if damping.is_finite() && stiffness.is_finite() && damping > 0.0 && stiffness > 0.0 {
            return Some(Curve::Spring(Spring { stiffness, damping }));
        }
        return None;
    }
    let parts: Vec<&str> = text.split(',').collect();
    if parts.len() == 4 {
        let nums: Option<Vec<f64>> = parts.iter().map(|p| p.trim().parse::<f64>().ok()).collect();
        let nums = nums?;
        if nums.iter().all(|n| n.is_finite())
            && (0.0..=1.0).contains(&nums[0])
            && (0.0..=1.0).contains(&nums[2])
        {
            return Some(Curve::Bezier([nums[0], nums[1], nums[2], nums[3]]));
        }
    }
    None
}

/// A built-in name without what Umbriel ignores in it: case, `-`, `_` and spaces.
fn builtin_key(name: &str) -> String {
    name.trim()
        .chars()
        .filter(|c| !matches!(c, '-' | '_' | ' '))
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

/// Whether both are spellings of the same built-in name.
pub fn same_builtin(a: &str, b: &str) -> bool {
    builtin_key(a) == builtin_key(b)
}

/// Resolves a built-in Umbriel curve name (ignoring case, `-`, `_` and spaces).
///
/// Umbriel does not report these shapes, so they are copied from `src/core/animation.cpp` of
/// Umbriel 1.1.0.
pub fn resolve_builtin(name: &str) -> Option<Curve> {
    let key = builtin_key(name);
    let spring = |damping, stiffness| Curve::Spring(Spring { stiffness, damping });
    Some(match key.as_str() {
        "linear" => Curve::Bezier([0.0, 0.0, 1.0, 1.0]),
        "snappy" | "default" => Curve::Bezier([0.05, 0.9, 0.1, 1.05]),
        "defaultspring" => spring(0.75, 100.0),
        "bouncy" => spring(0.5, 120.0),
        "smooth" => spring(0.9, 90.0),
        "stiff" => spring(0.8, 200.0),
        "bounce" | "easeoutbounce" => Curve::Easing(Easing::OutBounce),
        "easeinbounce" => Curve::Easing(Easing::InBounce),
        "easeinoutbounce" => Curve::Easing(Easing::InOutBounce),
        "elastic" | "easeoutelastic" => Curve::Easing(Easing::OutElastic),
        "easeinelastic" => Curve::Easing(Easing::InElastic),
        "easeinoutelastic" => Curve::Easing(Easing::InOutElastic),
        "easeinquad" => Curve::Easing(Easing::InQuad),
        "easeoutquad" | "quad" => Curve::Easing(Easing::OutQuad),
        "easeinoutquad" => Curve::Easing(Easing::InOutQuad),
        "easeincubic" | "easein" => Curve::Easing(Easing::InCubic),
        "easeoutcubic" | "easeout" | "ease" | "cubic" => Curve::Easing(Easing::OutCubic),
        "easeinoutcubic" | "easeinout" => Curve::Easing(Easing::InOutCubic),
        "easeinquart" => Curve::Easing(Easing::InQuart),
        "easeoutquart" | "quart" => Curve::Easing(Easing::OutQuart),
        "easeinoutquart" => Curve::Easing(Easing::InOutQuart),
        "easeinquint" => Curve::Easing(Easing::InQuint),
        "easeoutquint" => Curve::Bezier([0.23, 1.0, 0.32, 1.0]),
        "quint" => Curve::Easing(Easing::OutQuint),
        "easeinoutquint" => Curve::Easing(Easing::InOutQuint),
        "easeinsine" => Curve::Easing(Easing::InSine),
        "easeoutsine" => Curve::Easing(Easing::OutSine),
        "easeinoutsine" => Curve::Easing(Easing::InOutSine),
        "easeinexpo" => Curve::Easing(Easing::InExpo),
        "easeoutexpo" | "expo" => Curve::Easing(Easing::OutExpo),
        "easeinoutexpo" => Curve::Easing(Easing::InOutExpo),
        "easeincirc" => Curve::Easing(Easing::InCirc),
        "easeoutcirc" | "circ" => Curve::Easing(Easing::OutCirc),
        "easeinoutcirc" => Curve::Easing(Easing::InOutCirc),
        "easeinback" => Curve::Easing(Easing::InBack),
        "easeoutback" | "overshoot" | "back" => Curve::Easing(Easing::OutBack),
        "easeinoutback" => Curve::Easing(Easing::InOutBack),
        _ => return None,
    })
}

fn subtable<'a>(root: &'a Table, key: &str) -> Option<&'a Table> {
    root.get("animation")?.get(key)?.as_table()
}

fn parse_bezier_value(val: &Value) -> Option<[f64; 4]> {
    let arr = val.as_array()?;
    if arr.len() != 4 {
        return None;
    }
    let num = |v: &Value| v.as_float().or_else(|| v.as_integer().map(|i| i as f64));
    let pts = [num(&arr[0])?, num(&arr[1])?, num(&arr[2])?, num(&arr[3])?];
    pts.iter().all(|n| n.is_finite()).then_some(pts)
}

fn parse_spring_value(val: &Value) -> Option<Spring> {
    let table = val.as_table()?;
    let num = |key: &str| {
        let v = table.get(key)?;
        v.as_float().or_else(|| v.as_integer().map(|i| i as f64))
    };
    let stiffness = num("stiffness")?;
    let damping = num("damping")?;
    (stiffness.is_finite() && damping.is_finite()).then_some(Spring { stiffness, damping })
}

/// Custom Bézier curves owned by the app (`animation.beziers`).
pub fn owned_beziers(owned: &Table) -> BTreeMap<String, [f64; 4]> {
    subtable(owned, "beziers")
        .into_iter()
        .flatten()
        .filter_map(|(name, val)| Some((name.clone(), parse_bezier_value(val)?)))
        .collect()
}

/// Custom Bézier curves coming from external includes (not owned and not deleted from `saved`).
pub fn external_beziers(
    owned: &Table,
    saved: &Table,
    effective: &Table,
) -> BTreeMap<String, [f64; 4]> {
    let own = subtable(owned, "beziers");
    let sav = subtable(saved, "beziers");
    subtable(effective, "beziers")
        .into_iter()
        .flatten()
        .filter(|(name, _)| {
            own.is_none_or(|t| !t.contains_key(name.as_str()))
                && sav.is_none_or(|t| !t.contains_key(name.as_str()))
        })
        .filter_map(|(name, val)| Some((name.clone(), parse_bezier_value(val)?)))
        .collect()
}

/// Custom springs owned by the app (`animation.springs`).
pub fn owned_springs(owned: &Table) -> BTreeMap<String, Spring> {
    subtable(owned, "springs")
        .into_iter()
        .flatten()
        .filter_map(|(name, val)| Some((name.clone(), parse_spring_value(val)?)))
        .collect()
}

/// Custom springs coming from external includes (not owned and not deleted from `saved`).
pub fn external_springs(
    owned: &Table,
    saved: &Table,
    effective: &Table,
) -> BTreeMap<String, Spring> {
    let own = subtable(owned, "springs");
    let sav = subtable(saved, "springs");
    subtable(effective, "springs")
        .into_iter()
        .flatten()
        .filter(|(name, _)| {
            own.is_none_or(|t| !t.contains_key(name.as_str()))
                && sav.is_none_or(|t| !t.contains_key(name.as_str()))
        })
        .filter_map(|(name, val)| Some((name.clone(), parse_spring_value(val)?)))
        .collect()
}

/// Whether a custom curve or spring that `name` refers to is saved on disk (in `effective`).
pub fn is_saved(name: &str, effective: &Table) -> bool {
    ["beziers", "springs"]
        .into_iter()
        .filter_map(|key| subtable(effective, key))
        .any(|table| table.keys().any(|own| same_name(name, own)))
}

/// Rounds a float to at most three decimals (matching UI-001).
pub fn round3(n: f64) -> f64 {
    let r = (n * 1000.0).round() / 1000.0;
    if !r.is_finite() {
        // Too large to have decimals.
        n
    } else if r == 0.0 {
        0.0
    } else {
        r
    }
}

/// Sets `animation.beziers.<name>`, clamping `x1` and `x2` to `[0.0, 1.0]` and rounding to 3
/// decimals.
pub fn set_bezier(owned: &mut Table, name: &str, points: [f64; 4]) {
    let arr = vec![
        Value::Float(round3(points[0].clamp(0.0, 1.0))),
        Value::Float(round3(points[1])),
        Value::Float(round3(points[2].clamp(0.0, 1.0))),
        Value::Float(round3(points[3])),
    ];
    let path = [
        "animation".to_owned(),
        "beziers".to_owned(),
        name.to_owned(),
    ];
    value::set(owned, &path, Value::Array(arr));
}

/// Removes `animation.beziers.<name>` from owned configuration, pruning empty parent tables.
pub fn remove_bezier(owned: &mut Table, name: &str) {
    let path = [
        "animation".to_owned(),
        "beziers".to_owned(),
        name.to_owned(),
    ];
    value::unset(owned, &path);
}

/// Sets `animation.springs.<name>` with rounded `stiffness` and `damping`.
pub fn set_spring(owned: &mut Table, name: &str, spring: Spring) {
    let path = [
        "animation".to_owned(),
        "springs".to_owned(),
        name.to_owned(),
    ];
    // Keeps settings from a newer Umbriel.
    let current = value::get(owned, &path).and_then(Value::as_table);
    let mut table = current.cloned().unwrap_or_default();
    table.insert("stiffness".into(), Value::Float(round3(spring.stiffness)));
    table.insert("damping".into(), Value::Float(round3(spring.damping)));
    value::set(owned, &path, Value::Table(table));
}

/// Removes `animation.springs.<name>` from owned configuration, pruning empty parent tables.
pub fn remove_spring(owned: &mut Table, name: &str) {
    let path = [
        "animation".to_owned(),
        "springs".to_owned(),
        name.to_owned(),
    ];
    value::unset(owned, &path);
}

/// Errors when validating a new custom curve or spring name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameError {
    Empty,
    Duplicate,
}

/// Validates a new custom curve or spring name against all active custom curves and springs.
pub fn validate_name(
    raw: &str,
    owned: &Table,
    saved: &Table,
    effective: &Table,
) -> Result<String, NameError> {
    let name = raw.trim();
    if name.is_empty() {
        return Err(NameError::Empty);
    }
    let active = ActiveCurves::read(owned, saved, effective);
    if active.custom(name).is_some() {
        return Err(NameError::Duplicate);
    }
    Ok(name.to_owned())
}

/// A setting currently referencing a custom curve or spring.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CurveUsage {
    /// Schema path of the setting (e.g. `"animation.windows_in.curve"`).
    pub path: String,
    /// `true` if the value comes from an external file rather than owned configuration.
    pub external: bool,
}

/// Returns every `format = "curve"` setting in the schema that currently references `name`
/// (either in owned configuration or from an external file).
pub fn usages(
    name: &str,
    schema: &Schema,
    owned: &Table,
    saved: &Table,
    effective: &Table,
) -> Vec<CurveUsage> {
    let mut found = Vec::new();
    for opt in &schema.options {
        if opt.format.as_deref() != Some("curve") || !opt.is_fixed() {
            continue;
        }
        let segments = opt.segments();
        if let Some(own) = value::get(owned, &segments).and_then(Value::as_str) {
            if same_name(own, name) {
                found.push(CurveUsage {
                    path: opt.path.clone(),
                    external: false,
                });
            }
        } else if value::get(saved, &segments).is_none()
            && value::get(effective, &segments)
                .and_then(Value::as_str)
                .is_some_and(|theirs| same_name(theirs, name))
        {
            found.push(CurveUsage {
                path: opt.path.clone(),
                external: true,
            });
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_schema() -> Schema {
        Schema::parse(
            r#"{
                "version": "1.1.0",
                "options": [
                    {"path": "animation.curve", "type": "string", "format": "curve"},
                    {"path": "animation.windows_in.curve", "type": "string", "format": "curve"},
                    {"path": "animation.beziers", "type": "map"},
                    {"path": "animation.beziers.<name>", "type": "float_array", "format": "bezier"},
                    {"path": "animation.springs", "type": "map"},
                    {"path": "animation.springs.<name>", "type": "table"},
                    {"path": "animation.springs.<name>.stiffness", "type": "float", "min": 1.0, "max": 10000.0},
                    {"path": "animation.springs.<name>.damping", "type": "float", "min": 0.01, "max": 5.0}
                ]
            }"#,
        )
        .unwrap()
    }

    #[test]
    fn rel03_changing_a_spring_keeps_settings_of_a_newer_umbriel() {
        let mut owned: Table = "[animation.springs.jump]\nstiffness = 1.0\nmass = 2.0"
            .parse()
            .unwrap();
        set_spring(&mut owned, "jump", DEFAULT_SPRING);
        let expected: Table =
            "[animation.springs.jump]\nstiffness = 300.0\nmass = 2.0\ndamping = 0.8"
                .parse()
                .unwrap();
        assert_eq!(owned, expected);
    }

    #[test]
    fn bezier_sampling_starts_at_zero_ends_at_one_and_preserves_overshoot() {
        let linear = Curve::Bezier([0.0, 0.0, 1.0, 1.0]).sample(10);
        assert_eq!(linear.first(), Some(&(0.0, 0.0)));
        assert_eq!(linear.last(), Some(&(1.0, 1.0)));
        assert!((linear[5].0 - 0.5).abs() < 1e-9);
        assert!((linear[5].1 - 0.5).abs() < 1e-9);

        let overshoot = Curve::Bezier([0.34, 1.56, 0.64, 1.0]).sample(40);
        assert!(overshoot.iter().any(|&(_, y)| y > 1.0));
    }

    #[test]
    fn spring_regimes_underdamped_critical_and_overdamped() {
        let under = Spring {
            stiffness: 300.0,
            damping: 0.4,
        };
        let pts = Curve::Spring(under).sample(80);
        assert_eq!(pts.first(), Some(&(0.0, 0.0)));
        assert!(pts.iter().any(|&(_, y)| y > 1.05));
        assert!((pts.last().unwrap().1 - 1.0).abs() < 0.05);

        let critical = Spring {
            stiffness: 400.0,
            damping: 1.0,
        };
        let pts_c = Curve::Spring(critical).sample(80);
        assert!(
            pts_c
                .iter()
                .all(|&(_, y)| (-1e-6..=1.0 + 1e-6).contains(&y))
        );
        assert!((pts_c.last().unwrap().1 - 1.0).abs() < 0.02);

        let over = Spring {
            stiffness: 400.0,
            damping: 1.8,
        };
        let pts_o = Curve::Spring(over).sample(80);
        assert!(
            pts_o
                .iter()
                .all(|&(_, y)| (-1e-6..=1.0 + 1e-6).contains(&y))
        );
        assert!((pts_o.last().unwrap().1 - 1.0).abs() < 0.05);
    }

    #[test]
    fn resolve_handles_builtins_customs_and_inline_syntax() {
        let mut active = ActiveCurves::default();
        active
            .beziers
            .insert("my_curve".into(), [0.1, 0.9, 0.2, 1.0]);
        active.springs.insert(
            "my_spring".into(),
            Spring {
                stiffness: 500.0,
                damping: 0.7,
            },
        );

        assert_eq!(
            active.resolve("my_curve"),
            Some(Curve::Bezier([0.1, 0.9, 0.2, 1.0]))
        );
        assert_eq!(
            active.resolve("my_spring"),
            Some(Curve::Spring(Spring {
                stiffness: 500.0,
                damping: 0.7
            }))
        );
        assert!(active.resolve("ease-in-out").is_some());
        assert!(active.resolve("easeOutBack").is_some());
        assert!(active.resolve("bounce").is_some());
        assert!(active.resolve("elastic").is_some());
        assert_eq!(
            active.resolve("0.05,0.9,0.1,1.0"),
            Some(Curve::Bezier([0.05, 0.9, 0.1, 1.0]))
        );
        assert_eq!(
            active.resolve("spring:0.8,300"),
            Some(Curve::Spring(Spring {
                stiffness: 300.0,
                damping: 0.8
            }))
        );
        assert_eq!(active.resolve("-0.1,0.5,1.2,0.5"), None);
        assert_eq!(active.resolve("spring:0,300"), None);
        assert_eq!(active.resolve("no-such-curve"), None);
    }

    #[test]
    fn bezier_and_spring_crud_and_name_validation() {
        let mut owned = Table::new();
        let saved = Table::new();
        let mut effective = Table::new();
        set_bezier(&mut effective, "ext_bez", [0.2, 0.0, 0.8, 1.0]);

        assert_eq!(
            validate_name("   ", &owned, &saved, &effective),
            Err(NameError::Empty)
        );
        assert_eq!(
            validate_name("ext_bez", &owned, &saved, &effective),
            Err(NameError::Duplicate)
        );
        assert_eq!(
            validate_name(" silk ", &owned, &saved, &effective),
            Ok("silk".into())
        );

        set_bezier(&mut owned, "silk", [-0.2, 1.23456, 1.5, -0.3333]);
        assert_eq!(
            owned_beziers(&owned).get("silk"),
            Some(&[0.0, 1.235, 1.0, -0.333])
        );
        assert_eq!(
            validate_name("silk", &owned, &saved, &effective),
            Err(NameError::Duplicate)
        );

        set_spring(
            &mut owned,
            "snap",
            Spring {
                stiffness: 450.1234,
                damping: 0.7567,
            },
        );
        assert_eq!(
            owned_springs(&owned).get("snap"),
            Some(&Spring {
                stiffness: 450.123,
                damping: 0.757
            })
        );

        // Values too large for decimals stay as they are.
        assert_eq!(round3(f64::MAX), f64::MAX);

        let active = ActiveCurves::read(&owned, &saved, &effective);
        let found = |name: &str| active.find(name).map(|(own, _)| own.to_owned());
        assert_eq!(found("ext_bez").as_deref(), Some("ext_bez"));
        // By its name as it was defined, however the setting spells it.
        assert_eq!(found("Silk").as_deref(), Some("silk"));
        assert_eq!(found("SNAP").as_deref(), Some("snap"));
        assert_eq!(found("si-lk"), None);
        assert!(same_builtin("Ease-Out", "easeout"));
        assert!(!same_builtin("easein", "easeout"));

        remove_bezier(&mut owned, "silk");
        remove_spring(&mut owned, "snap");
        assert!(owned.is_empty());
    }

    #[test]
    fn usages_finds_owned_and_external_references_and_ignores_reset() {
        let schema = test_schema();
        let mut owned = Table::new();
        let mut saved = Table::new();
        let mut effective = Table::new();

        value::set(
            &mut owned,
            &["animation".into(), "curve".into()],
            Value::String("silk".into()),
        );
        value::set(
            &mut effective,
            &["animation".into(), "windows_in".into(), "curve".into()],
            Value::String("silk".into()),
        );

        let found = usages("silk", &schema, &owned, &saved, &effective);
        assert_eq!(
            found,
            vec![
                CurveUsage {
                    path: "animation.curve".into(),
                    external: false,
                },
                CurveUsage {
                    path: "animation.windows_in.curve".into(),
                    external: true,
                },
            ]
        );

        // If `windows_in.curve` was in `saved` (meaning the user reset it from owned), it is no
        // longer considered an external usage.
        value::set(
            &mut saved,
            &["animation".into(), "windows_in".into(), "curve".into()],
            Value::String("silk".into()),
        );
        let found = usages("silk", &schema, &owned, &saved, &effective);
        assert_eq!(
            found,
            vec![CurveUsage {
                path: "animation.curve".into(),
                external: false,
            }]
        );
    }

    #[test]
    fn look02_custom_names_ignore_case_like_umbriel() {
        let schema = test_schema();
        let mut owned = Table::new();
        let empty = Table::new();
        let spring = Spring {
            stiffness: 500.0,
            damping: 0.7,
        };
        set_spring(&mut owned, "silk", spring);
        let curve = ["animation".into(), "curve".into()];
        value::set(&mut owned, &curve, "Silk".into());
        let windows = ["animation".into(), "windows_in".into(), "curve".into()];
        let mut effective = Table::new();
        value::set(&mut effective, &windows, "SILK".into());

        let active = ActiveCurves::read(&owned, &empty, &effective);
        assert_eq!(active.resolve("Silk"), Some(Curve::Spring(spring)));
        assert_eq!(active.resolve("si-lk"), None);
        assert_eq!(active.resolve(" silk "), None);
        assert_eq!(
            validate_name("SILK", &owned, &empty, &effective),
            Err(NameError::Duplicate)
        );
        assert_eq!(
            validate_name("si-lk", &owned, &empty, &effective),
            Ok("si-lk".into())
        );
        let found = usages("silk", &schema, &owned, &empty, &effective);
        assert_eq!(found.len(), 2, "{found:?}");
        assert!(usages("si-lk", &schema, &owned, &empty, &effective).is_empty());
        assert!(is_saved("Silk", &owned));
        assert!(!is_saved("si-lk", &owned));

        // With both kinds under one name, Umbriel takes the curve.
        set_bezier(&mut owned, "SILK", DEFAULT_BEZIER);
        let active = ActiveCurves::read(&owned, &empty, &empty);
        assert_eq!(active.resolve("silk"), Some(Curve::Bezier(DEFAULT_BEZIER)));
    }

    #[test]
    fn look02_builtin_curves_have_umbriels_shapes() {
        let spring = |damping, stiffness| Curve::Spring(Spring { stiffness, damping });
        for (name, expected) in [
            ("linear", Curve::Bezier([0.0, 0.0, 1.0, 1.0])),
            ("ease", Curve::Easing(Easing::OutCubic)),
            ("easein", Curve::Easing(Easing::InCubic)),
            ("easeout", Curve::Easing(Easing::OutCubic)),
            ("easeinout", Curve::Easing(Easing::InOutCubic)),
            ("smooth", spring(0.9, 90.0)),
            ("snappy", Curve::Bezier([0.05, 0.9, 0.1, 1.05])),
            ("default", Curve::Bezier([0.05, 0.9, 0.1, 1.05])),
            ("stiff", spring(0.8, 200.0)),
            ("overshoot", Curve::Easing(Easing::OutBack)),
            ("bouncy", spring(0.5, 120.0)),
            ("defaultspring", spring(0.75, 100.0)),
            ("bounce", Curve::Easing(Easing::OutBounce)),
            ("elastic", Curve::Easing(Easing::OutElastic)),
            ("easeoutquint", Curve::Bezier([0.23, 1.0, 0.32, 1.0])),
            ("quint", Curve::Easing(Easing::OutQuint)),
            ("Ease In-Out_Back", Curve::Easing(Easing::InOutBack)),
        ] {
            assert_eq!(resolve_builtin(name), Some(expected), "{name}");
        }
        // Umbriel's version of this one reaches further than the usual formula.
        assert!((Easing::InOutBack.eval(0.25) - -0.162_181_843_75).abs() < 1e-9);
    }

    #[test]
    fn springs_are_drawn_until_they_settle() {
        for (stiffness, damping) in [(90.0, 0.9), (120.0, 0.5), (4.0, 1.0), (10000.0, 0.05)] {
            let spring = Spring { stiffness, damping };
            let points = Curve::Spring(spring).sample(48);
            let last = points.last().unwrap();
            assert_eq!(last.0, 1.0);
            assert!((last.1 - 1.0).abs() < 1e-3, "{spring:?} {last:?}");
        }
        let slowest = Spring {
            stiffness: 1.0,
            damping: 5.0,
        };
        assert_eq!(slowest.display_duration(), 10.0);
        // A stiff, barely damped spring swings many times, and every swing is drawn.
        let ringing = Spring {
            stiffness: 10000.0,
            damping: 0.05,
        };
        let points = Curve::Spring(ringing).sample(48);
        let crossings = points
            .windows(2)
            .filter(|pair| (pair[0].1 < 1.0) != (pair[1].1 < 1.0))
            .count();
        assert!(crossings > 40, "{crossings}");
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn look02_builtin_curves_are_the_same_kind_in_umbriel() {
        use crate::umbriel::{Umbriel, Validator};

        let umbriel = Umbriel::default();
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("config.toml");
        let mut names: Vec<String> = [
            "linear",
            "ease",
            "smooth",
            "snappy",
            "default",
            "stiff",
            "overshoot",
            "bouncy",
            "default-spring",
        ]
        .map(String::from)
        .into();
        names.extend(["easein", "ease-out", "ease in out"].map(String::from));
        for kind in [
            "quad", "cubic", "quart", "quint", "expo", "circ", "back", "elastic", "bounce",
        ] {
            names.push(kind.into());
            names.extend(["in", "out", "inout"].map(|way| format!("ease{way}{kind}")));
        }
        names.extend(["in", "out", "inout"].map(|way| format!("ease{way}sine")));
        for name in names {
            let curve = resolve_builtin(&name).unwrap_or_else(|| panic!("{name} is not drawn"));
            let config = format!("[animation]\ncurve = \"{name}\"\nduration_ms = 300\n");
            std::fs::write(&path, config).unwrap();
            let diagnostics = umbriel.validate(&path).unwrap();
            // Umbriel only mentions the duration when the curve is a spring.
            let spring = diagnostics
                .iter()
                .any(|d| d.message.contains("is a spring"));
            assert_eq!(diagnostics.len(), usize::from(spring), "{diagnostics:?}");
            assert_eq!(matches!(curve, Curve::Spring(_)), spring, "{name}");
        }
    }
}

//! Custom pointer acceleration, written as `custom <step> <points...>` (UI-001).
//!
//! Point number `i`, counted from 0, is the speed of the pointer while the hand moves at `i * step`.
//! libinput joins the points by straight lines and continues the last one. Speeds are in units of the
//! device per millisecond, before any correction for its resolution.

use std::fmt;
use std::ops::RangeInclusive;

/// What libinput accepts. Umbriel takes numbers beyond it, which then have no effect.
pub const POINTS: RangeInclusive<usize> = 2..=64;
pub const SPEED: RangeInclusive<f64> = 0.0..=10_000.0;
/// libinput also takes smaller steps, but values are saved with three decimals.
pub const STEP: RangeInclusive<f64> = 0.001..=10_000.0;

#[derive(Debug, Clone, PartialEq)]
pub struct Acceleration {
    /// The distance between two points, as a speed of the hand.
    pub step: f64,
    /// Speeds of the pointer.
    pub points: Vec<f64>,
}

impl Default for Acceleration {
    /// The pointer keeps pace with the hand, as without acceleration.
    fn default() -> Self {
        Self {
            step: 1.0,
            points: vec![0.0, 1.0, 2.0, 3.0, 4.0],
        }
    }
}

impl Acceleration {
    /// Reads what Umbriel would. `None` for other profiles and for what it rejects.
    pub fn parse(text: &str) -> Option<Self> {
        let mut words = text.split_ascii_whitespace();
        if !words.next()?.eq_ignore_ascii_case("custom") {
            return None;
        }
        let number = |word: &str| {
            // Umbriel does not take a plus sign.
            let number: f64 = (!word.starts_with('+')).then(|| word.parse().ok())??;
            (number.is_finite() && number >= 0.0).then_some(number)
        };
        let step = number(words.next()?).filter(|step| *step > 0.0)?;
        let points: Vec<f64> = words.map(number).collect::<Option<_>>()?;
        (points.len() >= *POINTS.start()).then_some(Self { step, points })
    }

    /// Adds a point where the curve would go on anyway, so that the pointer moves as before.
    pub fn add_point(&mut self) {
        if let [.., before, last] = self.points[..]
            && self.can_add()
        {
            let next = (2.0 * last - before).clamp(*SPEED.start(), *SPEED.end());
            self.points.push(crate::curves::round3(next));
        }
    }

    pub fn remove_last_point(&mut self) {
        if self.can_remove() {
            self.points.pop();
        }
    }

    pub fn can_add(&self) -> bool {
        self.points.len() < *POINTS.end()
    }

    pub fn can_remove(&self) -> bool {
        self.points.len() > *POINTS.start()
    }

    /// The speed of the hand at the last point.
    pub fn reach(&self) -> f64 {
        self.step * self.points.len().saturating_sub(1) as f64
    }
}

impl fmt::Display for Acceleration {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "custom {}", self.step)?;
        self.points
            .iter()
            .try_for_each(|point| write!(f, " {point}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn look08_reads_what_umbriel_accepts_and_keeps_its_numbers() {
        for (text, step, points) in [
            ("custom 0.2 0.0 0.5 1.0 2.0", 0.2, vec![0.0, 0.5, 1.0, 2.0]),
            (" Custom  1e-1\t.5 1. ", 0.1, vec![0.5, 1.0]),
            ("custom 0.12345 0 20000", 0.12345, vec![0.0, 20000.0]),
        ] {
            let read = Acceleration::parse(text).unwrap();
            assert_eq!((read.step, &read.points), (step, &points), "{text}");
            assert_eq!(Acceleration::parse(&read.to_string()), Some(read));
        }
    }

    #[test]
    fn look08_does_not_read_what_umbriel_rejects() {
        for text in [
            "",
            "flat",
            "adaptive",
            "custom",
            "custom 0.2",
            "custom 0.2 1",
            "custom 0 0 1",
            "custom -1 0 1",
            "custom 0.2 -1 1",
            "custom 0.2 nan 1",
            "custom inf 0 1",
            "custom 0.2 +1 2",
            "custom 0.2 0 x",
            "custom,0.2,0,1",
            "0.2,0.8,0.3,1.0",
        ] {
            assert_eq!(Acceleration::parse(text), None, "{text}");
        }
    }

    #[test]
    fn look08_points_are_added_on_the_line_and_stay_within_the_limits() {
        let mut curve = Acceleration::parse("custom 0.5 0 1 1.5").unwrap();
        curve.add_point();
        assert_eq!(curve.to_string(), "custom 0.5 0 1 1.5 2");

        // A falling line ends at zero, and a steep one at the limit.
        let mut falling = Acceleration::parse("custom 1 3 1").unwrap();
        falling.add_point();
        assert_eq!(falling.points, [3.0, 1.0, 0.0]);
        let mut steep = Acceleration::parse("custom 1 0 9000").unwrap();
        steep.add_point();
        assert_eq!(steep.points, [0.0, 9000.0, 10000.0]);

        for _ in 0..100 {
            curve.add_point();
        }
        assert_eq!(curve.points.len(), 64);
        for _ in 0..100 {
            curve.remove_last_point();
        }
        assert_eq!(curve.points, [0.0, 1.0]);
    }
}

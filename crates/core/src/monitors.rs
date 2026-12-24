//! Monitors as Umbriel reports them, and the geometry for arranging them.
//!
//! Positions and sizes are in logical pixels: the resolution after scaling and rotation.

use serde::{Deserialize, Deserializer};
use toml::{Table, Value};

fn string_or_null<'de, D: Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    Ok(Option::<String>::deserialize(deserializer)?.unwrap_or_default())
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Monitor {
    /// Connector, such as `DP-1`.
    pub name: String,
    /// Make, model and serial. Also accepted as a section name.
    #[serde(default, deserialize_with = "string_or_null")]
    pub config_name: String,
    #[serde(default, deserialize_with = "string_or_null")]
    pub make: String,
    #[serde(default, deserialize_with = "string_or_null")]
    pub model: String,
    #[serde(default)]
    pub modes: Vec<Mode>,
    pub scale: f64,
    pub transform: String,
    pub position: Position,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct Position {
    pub x: i64,
    pub y: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub struct Mode {
    pub width: i64,
    pub height: i64,
    pub refresh_mhz: i64,
    #[serde(default)]
    pub current: bool,
    #[serde(default)]
    pub preferred: bool,
}

impl Mode {
    /// Reads `1920x1080` or `1920x1080@59.94`. The refresh rate is 0 when it is left out.
    pub fn parse(text: &str) -> Option<Self> {
        let (size, rate) = text.split_once('@').unwrap_or((text, "0"));
        let (width, height) = size.split_once('x')?;
        let rate: f64 = rate.trim_end_matches("Hz").parse().ok()?;
        Some(Self {
            width: width.parse().ok()?,
            height: height.parse().ok()?,
            refresh_mhz: (rate * 1000.0).round() as i64,
            current: false,
            preferred: false,
        })
    }

    pub fn refresh(&self) -> f64 {
        self.refresh_mhz as f64 / 1000.0
    }
}

/// The spelling Umbriel's `mode` setting takes.
impl std::fmt::Display for Mode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}x{}", self.width, self.height)?;
        if self.refresh_mhz > 0 {
            write!(f, "@{}", self.refresh())?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Area {
    pub x: i64,
    pub y: i64,
    pub width: i64,
    pub height: i64,
}

impl Monitor {
    /// The name of the section that configures this monitor: an existing one if there is one, with
    /// the identity winning over the connector as in Umbriel, or else the connector.
    pub fn key(&self, outputs: Option<&Table>) -> String {
        let find = |name: &str| {
            (!name.is_empty()).then(|| {
                outputs?
                    .keys()
                    .find(|key| key.eq_ignore_ascii_case(name))
                    .cloned()
            })?
        };
        find(&self.config_name)
            .or_else(|| find(&self.name))
            .unwrap_or_else(|| self.name.clone())
    }

    /// The mode a `mode` setting selects.
    pub fn mode(&self, setting: Option<&str>) -> Option<Mode> {
        let size = |m: &Mode| m.width * m.height;
        let fallback = || {
            let preferred = self.modes.iter().find(|m| m.preferred);
            preferred
                .or_else(|| self.modes.iter().find(|m| m.current))
                .copied()
        };
        match setting {
            Some("highest_refresh") => self
                .modes
                .iter()
                .max_by_key(|m| (m.refresh_mhz, size(m)))
                .copied(),
            Some("highest_resolution") => self
                .modes
                .iter()
                .max_by_key(|m| (size(m), m.refresh_mhz))
                .copied(),
            Some(text) => Mode::parse(text).or_else(fallback),
            None => fallback(),
        }
    }

    /// Where the monitor sits with the settings in its section, falling back to where it is now.
    pub fn area(&self, section: Option<&Table>) -> Area {
        let get = |key: &str| section.and_then(|s| s.get(key));
        let mode = self.mode(get("mode").and_then(Value::as_str));
        let (width, height) = mode.map_or((1920, 1080), |m| (m.width, m.height));
        let scale = get("scale").and_then(number).unwrap_or(self.scale).max(0.1);
        let transform = get("transform")
            .and_then(Value::as_str)
            .unwrap_or(&self.transform);
        let logical = |pixels: i64| (pixels as f64 / scale).round() as i64;
        let (width, height) = if transform.ends_with("90") || transform.ends_with("270") {
            (logical(height), logical(width))
        } else {
            (logical(width), logical(height))
        };
        let (x, y) = get("position")
            .and_then(position)
            .unwrap_or((self.position.x, self.position.y));
        Area {
            x,
            y,
            width,
            height,
        }
    }
}

pub fn number(value: &Value) -> Option<f64> {
    value.as_float().or(value.as_integer().map(|n| n as f64))
}

pub fn position(value: &Value) -> Option<(i64, i64)> {
    match value.as_array()?.as_slice() {
        [x, y] => Some((x.as_integer()?, y.as_integer()?)),
        _ => None,
    }
}

impl Area {
    fn right(&self) -> i64 {
        self.x + self.width
    }

    fn bottom(&self) -> i64 {
        self.y + self.height
    }

    pub fn overlaps(&self, other: &Self) -> bool {
        self.x < other.right()
            && other.x < self.right()
            && self.y < other.bottom()
            && other.y < self.bottom()
    }

    /// Whether the pointer can cross from one to the other.
    pub fn touches(&self, other: &Self) -> bool {
        let shares_rows = self.y < other.bottom() && other.y < self.bottom();
        let shares_columns = self.x < other.right() && other.x < self.right();
        (shares_rows && (self.right() == other.x || other.right() == self.x))
            || (shares_columns && (self.bottom() == other.y || other.bottom() == self.y))
    }

    fn at(self, x: i64, y: i64) -> Self {
        Self { x, y, ..self }
    }
}

/// Pulls a dragged monitor onto edges and centers of the others that are within `reach`.
pub fn snap(moving: Area, others: &[Area], reach: i64) -> Area {
    let nearest = |at: i64, lines: Vec<i64>| {
        lines
            .into_iter()
            .min_by_key(|line| (line - at).abs())
            .filter(|line| (line - at).abs() <= reach)
            .unwrap_or(at)
    };
    let lines = |start: fn(&Area) -> i64, length: fn(&Area) -> i64| {
        let own = length(&moving);
        others
            .iter()
            .flat_map(|o| {
                let (from, size) = (start(o), length(o));
                [
                    from,
                    from + size,
                    from - own,
                    from + size - own,
                    from + (size - own) / 2,
                ]
            })
            .collect()
    };
    let x = nearest(moving.x, lines(|a| a.x, |a| a.width));
    let y = nearest(moving.y, lines(|a| a.y, |a| a.height));
    moving.at(x, y)
}

/// The closest place where a dropped monitor touches another and covers none.
pub fn settle(dropped: Area, others: &[Area]) -> Area {
    let free = |area: &Area| !others.iter().any(|o| o.overlaps(area));
    if others.is_empty() || (free(&dropped) && others.iter().any(|o| o.touches(&dropped))) {
        return dropped;
    }
    // Along a shared edge, keep enough contact for the pointer to find its way across.
    let contact = |a: i64, b: i64| (a.min(b) / 4).max(1);
    let mut places = Vec::new();
    for o in others {
        let rows = contact(o.height, dropped.height);
        let columns = contact(o.width, dropped.width);
        let mut ys = vec![
            dropped
                .y
                .clamp(o.y - dropped.height + rows, o.bottom() - rows),
        ];
        let mut xs = vec![
            dropped
                .x
                .clamp(o.x - dropped.width + columns, o.right() - columns),
        ];
        for other in others {
            ys.extend([other.y - dropped.height, other.bottom()]);
            xs.extend([other.x - dropped.width, other.right()]);
        }
        for y in ys {
            places.extend([dropped.at(o.x - dropped.width, y), dropped.at(o.right(), y)]);
        }
        for x in xs {
            places.extend([
                dropped.at(x, o.y - dropped.height),
                dropped.at(x, o.bottom()),
            ]);
        }
    }
    places
        .into_iter()
        .filter(|place| free(place) && others.iter().any(|o| o.touches(place)))
        .min_by_key(|place| (place.x - dropped.x).pow(2) + (place.y - dropped.y).pow(2))
        .unwrap_or(dropped)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(x: i64, y: i64, width: i64, height: i64) -> Area {
        Area {
            x,
            y,
            width,
            height,
        }
    }

    fn monitor() -> Monitor {
        let mode = |width, height, refresh_mhz, preferred| Mode {
            width,
            height,
            refresh_mhz,
            current: preferred,
            preferred,
        };
        Monitor {
            name: "DP-1".into(),
            config_name: "AOC 24G2 0x1".into(),
            make: "AOC".into(),
            model: "24G2".into(),
            modes: vec![
                mode(3840, 2160, 60000, true),
                mode(1920, 1080, 143981, false),
            ],
            scale: 1.0,
            transform: "normal".into(),
            position: Position { x: 100, y: 0 },
        }
    }

    fn table(text: &str) -> Table {
        text.parse().unwrap()
    }

    #[test]
    fn modes_read_and_write_umbriels_spelling() {
        for text in ["1920x1080", "1920x1080@60", "1920x1080@59.94"] {
            assert_eq!(Mode::parse(text).unwrap().to_string(), text);
        }
        assert!(Mode::parse("highest_refresh").is_none());
        let fastest = monitor().mode(Some("highest_refresh")).unwrap();
        assert_eq!(fastest.to_string(), "1920x1080@143.981");
    }

    #[test]
    fn area_uses_scale_rotation_and_position() {
        let monitor = monitor();
        assert_eq!(monitor.area(None), area(100, 0, 3840, 2160));
        let section = table("scale = 1.5\ntransform = \"flipped-90\"\nposition = [-5, 7]");
        assert_eq!(monitor.area(Some(&section)), area(-5, 7, 1440, 2560));
    }

    #[test]
    fn section_names_match_like_umbriel() {
        let monitor = monitor();
        assert_eq!(monitor.key(None), "DP-1");
        assert_eq!(monitor.key(Some(&table("[dp-1]"))), "dp-1");
        assert_eq!(
            monitor.key(Some(&table("[dp-1]\n[\"aoc 24g2 0x1\"]"))),
            "aoc 24g2 0x1"
        );
    }

    #[test]
    fn snapping_aligns_nearby_edges_only() {
        let other = [area(0, 0, 1920, 1080)];
        assert_eq!(
            snap(area(1900, 30, 1280, 720), &other, 50),
            area(1920, 0, 1280, 720)
        );
        assert_eq!(
            snap(area(2500, 300, 1280, 720), &other, 50),
            area(2500, 300, 1280, 720)
        );
    }

    #[test]
    fn null_identity_fields_deserialize_as_empty() {
        let monitor: Monitor = serde_json::from_value(serde_json::json!({
            "name": "HEADLESS-1",
            "config_name": null,
            "make": null,
            "model": null,
            "modes": [],
            "scale": 1.0,
            "transform": "normal",
            "position": { "x": 0, "y": 0 },
        }))
        .unwrap();
        assert_eq!(monitor.config_name, "");
        assert_eq!(monitor.make, "");
        assert_eq!(monitor.model, "");
        assert_eq!(monitor.key(Some(&table("[HEADLESS-1]"))), "HEADLESS-1");
    }

    #[test]
    fn dropped_monitors_touch_and_never_overlap() {
        let others = [area(0, 0, 1920, 1080), area(1920, 0, 1920, 1080)];
        for x in (-3000..5000).step_by(370) {
            for y in (-3000..3000).step_by(290) {
                let place = settle(area(x, y, 1280, 1024), &others);
                assert!(
                    !others.iter().any(|o| o.overlaps(&place)),
                    "{x},{y} -> {place:?}"
                );
                assert!(
                    others.iter().any(|o| o.touches(&place)),
                    "{x},{y} -> {place:?}"
                );
            }
        }
        let fine = area(-1280, 20, 1280, 1024);
        assert_eq!(settle(fine, &others), fine);
    }
}

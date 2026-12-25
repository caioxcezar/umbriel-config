//! Installed fonts, and the Pango font descriptions such as `Inter Bold 9` that Umbriel reads.

use std::process::Command;
use std::time::Duration;

use crate::umbriel::run_limited;

/// Listing takes milliseconds, unless fontconfig has to rebuild its cache first.
const TIMEOUT: Duration = Duration::from_secs(5);

/// Words at the end of a description that Pango reads as style, without their hyphens.
const STYLE_WORDS: &[&str] = &[
    "normal",
    "roman",
    "oblique",
    "italic",
    "smallcaps",
    "allsmallcaps",
    "petitecaps",
    "allpetitecaps",
    "unicase",
    "titlecaps",
    "thin",
    "ultralight",
    "extralight",
    "light",
    "semilight",
    "demilight",
    "book",
    "regular",
    "medium",
    "semibold",
    "demibold",
    "bold",
    "ultrabold",
    "extrabold",
    "heavy",
    "black",
    "ultraheavy",
    "extraheavy",
    "ultrablack",
    "extrablack",
    "ultracondensed",
    "extracondensed",
    "condensed",
    "semicondensed",
    "semiexpanded",
    "expanded",
    "extraexpanded",
    "ultraexpanded",
    "notrotated",
    "south",
    "upsidedown",
    "north",
    "rotatedleft",
    "east",
    "rotatedright",
    "west",
];

/// Names of the installed font families, without duplicates. Empty if fontconfig cannot tell.
pub fn installed() -> Vec<String> {
    let mut command = Command::new("fc-list");
    // The first name of a family is the one Pango lists it by.
    command.args(["--format", "%{family[0]}\n"]);
    match run_limited(&mut command, TIMEOUT) {
        Ok(output) if output.status.success() => {
            parse_families(&String::from_utf8_lossy(&output.stdout))
        }
        _ => Vec::new(),
    }
}

fn parse_families(listed: &str) -> Vec<String> {
    let mut families: Vec<String> = listed
        .lines()
        .map(str::trim)
        // A comma would separate two families in a description.
        .filter(|name| !name.is_empty() && !name.contains(','))
        .map(str::to_owned)
        .collect();
    families.sort_by_cached_key(|name| (name.to_lowercase(), name.clone()));
    families.dedup();
    families
}

/// A Pango font description, taken apart as Pango does.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Description {
    /// One family, or several separated by commas.
    pub family: String,
    style: Vec<String>,
    pub size: Option<f64>,
    /// The size is in pixels instead of points.
    pixels: bool,
    /// Variations and features, such as `@wght=200`.
    extra: Vec<String>,
}

impl Description {
    pub fn parse(text: &str) -> Self {
        let mut words: Vec<String> = text.split_whitespace().map(str::to_owned).collect();
        let extra = words
            .iter()
            .position(|word| word.starts_with(['@', '#']))
            .map(|start| words.split_off(start))
            .unwrap_or_default();
        let size = words.last().and_then(|word| parse_size(word));
        if size.is_some() {
            words.pop();
        }
        let style = words
            .iter()
            .rposition(|word| !is_style(word))
            .map_or(0, |last| last + 1);
        let style = words.split_off(style);
        Self {
            family: words.join(" ").trim_end_matches([',', ' ']).to_owned(),
            style,
            size: size.map(|(size, _)| size),
            pixels: size.is_some_and(|(_, pixels)| pixels),
            extra,
        }
    }

    pub fn is_family(&self, name: &str) -> bool {
        self.family.to_lowercase() == name.to_lowercase()
    }

    /// The same style and size in another family.
    pub fn with_family(&self, family: &str) -> Self {
        Self {
            family: family.to_owned(),
            ..self.clone()
        }
    }

    pub fn with_size(&self, size: f64) -> Self {
        Self {
            size: Some(size),
            ..self.clone()
        }
    }
}

impl std::fmt::Display for Description {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut words = Vec::new();
        if !self.family.is_empty() {
            // Otherwise the end of a name such as "Noto Sans Light" would be read as style.
            let last = self
                .family
                .split([' ', ','])
                .next_back()
                .unwrap_or_default();
            let ambiguous = is_style(last) || parse_size(last).is_some();
            words.push(format!(
                "{}{}",
                self.family,
                if ambiguous { "," } else { "" }
            ));
        }
        words.extend(self.style.iter().cloned());
        if let Some(size) = self.size {
            words.push(format!("{size}{}", if self.pixels { "px" } else { "" }));
        }
        words.extend(self.extra.iter().cloned());
        f.write_str(&words.join(" "))
    }
}

fn is_style(word: &str) -> bool {
    let word = word.replace('-', "").to_lowercase();
    STYLE_WORDS.contains(&word.as_str())
}

/// The number, and whether it is in pixels.
fn parse_size(word: &str) -> Option<(f64, bool)> {
    let number = word.strip_suffix("px");
    let digits = number.unwrap_or(word);
    let plain = digits.starts_with(|c: char| c.is_ascii_digit())
        && digits.chars().all(|c| c.is_ascii_digit() || c == '.');
    let size = plain.then(|| digits.parse().ok()).flatten()?;
    Some((size, number.is_some()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn look03_families_are_sorted_without_duplicates() {
        assert_eq!(
            parse_families("Noto Sans\nadwaita Sans\nNoto Sans\n\nA, B\nInter\n"),
            ["adwaita Sans", "Inter", "Noto Sans"]
        );
    }

    #[test]
    fn look03_descriptions_are_read_as_pango_does() {
        // Family and size, as Pango itself reads the same text.
        for (text, family, size) in [
            ("sans 10", "sans", Some(10.0)),
            ("Inter Bold 9", "Inter", Some(9.0)),
            ("Inter, Bold 9", "Inter", Some(9.0)),
            ("Inter,sans Semi-Bold 9.5", "Inter,sans", Some(9.5)),
            ("Noto Sans Light, 10", "Noto Sans Light", Some(10.0)),
            ("Noto Sans Light 10", "Noto Sans", Some(10.0)),
            ("Noto Sans Symbols 2 10", "Noto Sans Symbols 2", Some(10.0)),
            ("Foo 2", "Foo", Some(2.0)),
            ("sans 12px", "sans", Some(12.0)),
            ("Inter 10 @wght=200", "Inter", Some(10.0)),
            ("Inter Bold", "Inter", None),
            ("Medium 10", "", Some(10.0)),
            ("", "", None),
        ] {
            let read = Description::parse(text);
            assert_eq!((read.family.as_str(), read.size), (family, size), "{text}");
        }
    }

    #[test]
    fn look03_changing_one_part_keeps_the_others() {
        let font = Description::parse("Inter Bold Italic 9.5px @wght=200");
        assert_eq!(
            font.with_family("Noto Sans Light").to_string(),
            "Noto Sans Light, Bold Italic 9.5px @wght=200"
        );
        assert_eq!(
            font.with_size(12.0).to_string(),
            "Inter Bold Italic 12px @wght=200"
        );
        assert_eq!(
            Description::parse("sans").with_size(10.0).to_string(),
            "sans 10"
        );
    }

    #[test]
    fn look03_written_descriptions_read_back_the_same() {
        for family in [
            "Inter",
            "Noto Sans Light",
            "Noto Sans Symbols 2",
            "A,Medium",
        ] {
            for text in ["sans 10", "sans Bold 10", "sans"] {
                let font = Description::parse(text).with_family(family);
                assert_eq!(Description::parse(&font.to_string()), font);
            }
        }
    }
}

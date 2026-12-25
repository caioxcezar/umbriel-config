//! What this system offers for settings that name something installed.

use crate::graphics::{self, Card};
use crate::{fonts, keyboards, pointers};

/// Anything that cannot be read is left empty. Values can then still be typed.
#[derive(Debug, Clone, Default)]
pub struct Installed {
    pub fonts: Vec<String>,
    pub keyboards: keyboards::Catalog,
    /// Value of the setting and name of each theme.
    pub pointer_themes: Vec<(String, String)>,
    pub cards: Vec<Card>,
}

impl Installed {
    pub fn read() -> Self {
        Self {
            fonts: fonts::installed(),
            keyboards: keyboards::Catalog::installed(),
            pointer_themes: pointers::installed(),
            cards: graphics::connected(),
        }
    }
}

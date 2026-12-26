//! Everything the settings app knows about Umbriel's configuration, without any GUI code.

pub mod acceleration;
pub mod action;
pub mod app_settings;
pub mod curves;
pub mod effects;
pub mod environment;
pub mod fonts;
pub mod global_shortcuts;
pub mod graphics;
pub mod input_devices;
pub mod installed;
pub mod keybinds;
pub mod keyboards;
pub mod layers;
pub mod layout;
pub mod list;
pub mod merge;
pub mod monitors;
pub mod pointers;
pub mod restart;
pub mod sandbox;
pub mod schema;
pub mod scratchpads;
pub mod store;
pub mod umbriel;
pub mod updates;
pub mod value;
pub mod windows;
pub mod workspaces;

pub use toml::{Table, Value};

/// Typed so the app can word every case in the user's language. `Display` is only for logs.
#[derive(Debug)]
pub enum Error {
    Io(std::path::PathBuf, std::io::Error),
    Parse(std::path::PathBuf, String),
    /// `include.files` is not an array of strings.
    IncludeList(std::path::PathBuf),
    IncludeDepth(std::path::PathBuf),
    /// Umbriel rejected the generated files. Nothing was installed.
    Rejected(Vec<umbriel::Diagnostic>),
    /// Files changed outside the app since it last wrote them.
    Drifted(Vec<String>),
    /// The configuration changed between planning and taking over.
    ChangedSinceRead,
    NotManaged,
    NotABackup(std::path::PathBuf),
    CannotRunUmbriel(std::io::Error),
    /// Umbriel did not exit within the configured time limit.
    TimedOut,
    UnexpectedReply(String),
    /// A runtime change Umbriel refused, in its own words.
    Refused(String),
    Internal(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;

pub(crate) trait IoContext<T> {
    fn at(self, path: &std::path::Path) -> Result<T>;
}

impl<T> IoContext<T> for std::io::Result<T> {
    fn at(self, path: &std::path::Path) -> Result<T> {
        self.map_err(|error| Error::Io(path.to_owned(), error))
    }
}

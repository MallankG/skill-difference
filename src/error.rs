//! The one error type used across the crate.

use std::fmt;

use serde::Serialize;

pub type Result<T> = std::result::Result<T, Error>;

/// What went wrong, in a form that both people and programs can use.
#[derive(Debug, Serialize)]
pub struct Error {
    pub code: Code,
    /// A plain sentence for the person using the tool.
    pub message: String,
    /// Paths or names the person needs to decide what to do.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub details: Vec<String>,
    /// With `NeedsConfirmation`: what the person has to agree to.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub needs: Vec<Need>,
}

/// Something to agree to before an action goes on. The first three have the
/// same names as the fields of `library::Confirm`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Need {
    /// Other agents or places are affected too.
    Shared,
    /// The person's own edits are replaced or moved away.
    Edited,
    /// The new version of a skill has new risks.
    Danger,
    /// Everybody can read the backup's repository.
    Public,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Code {
    /// The thing asked for does not exist.
    NotFound,
    /// Something else is already at the target path.
    Conflict,
    /// The action would affect more than asked. Repeat it with a confirmation.
    NeedsConfirmation,
    /// The request itself is wrong.
    Invalid,
    /// This agent or system cannot do that.
    Unsupported,
    Network,
    Git,
    Io,
    Database,
}

impl Error {
    pub fn new(code: Code, message: impl Into<String>) -> Self {
        Self { code, message: message.into(), details: Vec::new(), needs: Vec::new() }
    }

    pub fn with_details(mut self, details: impl IntoIterator<Item = String>) -> Self {
        self.details = details.into_iter().collect();
        self
    }

    /// The action stops here until the person agrees to all of `needs`.
    pub fn needs_confirmation(message: impl Into<String>, needs: &[Need]) -> Self {
        Self { needs: needs.to_vec(), ..Self::new(Code::NeedsConfirmation, message) }
    }

    pub fn not_found(message: impl Into<String>) -> Self {
        Self::new(Code::NotFound, message)
    }

    pub fn invalid(message: impl Into<String>) -> Self {
        Self::new(Code::Invalid, message)
    }

    pub fn conflict(message: impl Into<String>) -> Self {
        Self::new(Code::Conflict, message)
    }

    /// Wraps a file error and names the path, which `io::Error` leaves out.
    pub fn io(path: &std::path::Path, error: std::io::Error) -> Self {
        Self::new(Code::Io, format!("{}: {error}", path.display()))
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)?;
        for detail in &self.details {
            write!(f, "\n  {detail}")?;
        }
        Ok(())
    }
}

impl std::error::Error for Error {}

impl From<rusqlite::Error> for Error {
    fn from(error: rusqlite::Error) -> Self {
        Self::new(Code::Database, format!("Saved data problem: {error}"))
    }
}

impl From<serde_json::Error> for Error {
    fn from(error: serde_json::Error) -> Self {
        Self::invalid(format!("Could not read JSON: {error}"))
    }
}

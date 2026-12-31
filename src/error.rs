use std::fmt;
use std::io;

#[derive(Debug)]
pub struct SbxnError(pub String);

pub type Result<T> = std::result::Result<T, SbxnError>;

impl SbxnError {
    pub fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}

impl fmt::Display for SbxnError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for SbxnError {}

impl From<io::Error> for SbxnError {
    fn from(value: io::Error) -> Self {
        Self(value.to_string())
    }
}

impl From<serde_json::Error> for SbxnError {
    fn from(value: serde_json::Error) -> Self {
        Self(value.to_string())
    }
}

impl From<toml::de::Error> for SbxnError {
    fn from(value: toml::de::Error) -> Self {
        Self(value.to_string())
    }
}

impl From<toml::ser::Error> for SbxnError {
    fn from(value: toml::ser::Error) -> Self {
        Self(value.to_string())
    }
}

#[macro_export]
macro_rules! bail {
    ($($arg:tt)*) => {
        return Err($crate::error::SbxnError::new(format!($($arg)*)))
    };
}

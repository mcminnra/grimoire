use serde::Serialize;
use serde::ser::{SerializeStruct, Serializer};

/// Why a log didn't load cleanly.
///
/// A log with an error still loads, titled after its file stem.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LogError {
    #[error("could not read file: {0}")]
    Io(String),
    /// Anything that prevents reading the metadata: a missing or unclosed fence, malformed YAML, or YAML that isn't a mapping.
    #[error("{0}")]
    Parse(String),
}

impl LogError {
    /// Returns the stable camelCase name of the variant for the frontend.
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Io(_) => "io",
            Self::Parse(_) => "parse",
        }
    }
}

impl Serialize for LogError {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut state = serializer.serialize_struct("LogError", 2)?;
        state.serialize_field("kind", self.kind())?;
        state.serialize_field("message", &self.to_string())?;
        state.end()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serializes_as_kind_and_message() {
        assert_eq!(
            serde_json::to_value(LogError::Parse("bad yaml".into())).unwrap(),
            serde_json::json!({ "kind": "parse", "message": "bad yaml" })
        );
    }
}

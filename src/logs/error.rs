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

//! The log shape sent to the frontend, mirrored by `LogView` in `src/lib/log.ts`.

use serde::Serialize;

use super::error::LogError;
use super::log::Log;
use super::metadata::LogMetadata;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LogView {
    pub file_name: String,
    pub source: Option<String>,
    pub metadata: LogMetadata,
    pub body: String,
    pub error: Option<LogError>,
}

impl From<&Log> for LogView {
    fn from(log: &Log) -> Self {
        Self {
            file_name: log.file_name().to_owned(),
            source: log.source.clone(),
            metadata: log.metadata.clone(),
            body: log.body.clone(),
            error: log.error.clone(),
        }
    }
}

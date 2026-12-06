use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppRuntimeInfo {
    pub app_name: String,
    pub app_version: String,
    pub protocol_version: u32,
    pub os: String,
    pub arch: String,
    pub media_engine_target: String,
    pub log_directory: String,
}

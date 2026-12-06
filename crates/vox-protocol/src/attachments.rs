use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AttachmentDto {
    pub id: Uuid,
    pub message_id: Option<Uuid>,
    pub uploader_id: Uuid,
    pub original_name: String,
    pub mime_type: String,
    pub size_bytes: i64,
    pub sha256_hex: String,
    pub is_inline_image: bool,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AttachmentDataDto {
    pub id: Uuid,
    pub original_name: String,
    pub mime_type: String,
    pub size_bytes: i64,
    pub base64_data: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct NotificationPreferencesDto {
    pub desktop_notifications: bool,
    pub notification_sounds: bool,
    pub show_message_previews: bool,
    pub mentions_only: bool,
    #[serde(default)]
    pub muted_community_ids: Vec<Uuid>,
    #[serde(default)]
    pub muted_channel_ids: Vec<Uuid>,
}

impl Default for NotificationPreferencesDto {
    fn default() -> Self {
        Self {
            desktop_notifications: true,
            notification_sounds: true,
            show_message_previews: true,
            mentions_only: false,
            muted_community_ids: Vec::new(),
            muted_channel_ids: Vec::new(),
        }
    }
}

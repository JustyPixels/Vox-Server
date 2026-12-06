use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FriendUserDto {
    pub user_id: Uuid,
    pub username: String,
    pub display_name: String,
    pub status: String,
    pub custom_status: Option<String>,
    pub since: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FriendRequestDto {
    pub id: Uuid,
    pub direction: String,
    pub user_id: Uuid,
    pub username: String,
    pub display_name: String,
    pub status: String,
    pub custom_status: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BlockedUserDto {
    pub user_id: Uuid,
    pub username: String,
    pub display_name: String,
    pub blocked_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FriendsOverviewResponse {
    pub friends: Vec<FriendUserDto>,
    pub incoming_requests: Vec<FriendRequestDto>,
    pub outgoing_requests: Vec<FriendRequestDto>,
    pub blocked: Vec<BlockedUserDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SendFriendRequestPayload {
    pub username: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SendFriendRequestResponse {
    pub status: String,
    pub request: Option<FriendRequestDto>,
    pub friend: Option<FriendUserDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PresenceUpdateData {
    pub status: String,
    pub custom_status: Option<String>,
}

use std::{collections::HashMap, sync::Arc};

use sqlx::PgPool;
use tokio::sync::Mutex;
use uuid::Uuid;
use vox_protocol::{
    GatewayServerEvent, VoiceChannelMediaStateData, VoiceChannelParticipantDto,
    VoiceChannelStateDto,
};

use crate::gateway::GatewayHub;

#[derive(Debug, Clone)]
struct ChannelBucket {
    community_id: Uuid,
    participants: HashMap<Uuid, VoiceChannelParticipantDto>,
}

#[derive(Debug, Default)]
pub struct VoiceChannelManager {
    channels: Mutex<HashMap<Uuid, ChannelBucket>>,
}

impl VoiceChannelManager {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    fn build_state(channel_id: Uuid, bucket: &ChannelBucket) -> VoiceChannelStateDto {
        let mut participants: Vec<VoiceChannelParticipantDto> =
            bucket.participants.values().cloned().collect();
        participants.sort_by(|a, b| a.display_name.cmp(&b.display_name));
        VoiceChannelStateDto {
            channel_id,
            community_id: bucket.community_id,
            participants,
        }
    }

    pub async fn join_channel(
        &self,
        pool: &PgPool,
        gateway: &Arc<GatewayHub>,
        community_id: Uuid,
        channel_id: Uuid,
        participant: VoiceChannelParticipantDto,
    ) {
        // Leave any previous voice channel first
        let previous_channels: Vec<Uuid> = {
            let channels = self.channels.lock().await;
            channels
                .iter()
                .filter(|(cid, b)| {
                    **cid != channel_id && b.participants.contains_key(&participant.user_id)
                })
                .map(|(cid, _)| *cid)
                .collect()
        };
        for prev_cid in previous_channels {
            self.leave_channel(pool, gateway, prev_cid, participant.user_id)
                .await;
        }

        let state_dto = {
            let mut channels = self.channels.lock().await;
            let bucket = channels.entry(channel_id).or_insert_with(|| ChannelBucket {
                community_id,
                participants: HashMap::new(),
            });
            bucket.participants.insert(participant.user_id, participant);
            Self::build_state(channel_id, bucket)
        };

        gateway
            .broadcast_to_channel(
                pool,
                channel_id,
                GatewayServerEvent::VoiceChannelState(state_dto),
            )
            .await;
    }

    pub async fn leave_channel(
        &self,
        pool: &PgPool,
        gateway: &Arc<GatewayHub>,
        channel_id: Uuid,
        user_id: Uuid,
    ) {
        let state_dto = {
            let mut channels = self.channels.lock().await;
            let Some(bucket) = channels.get_mut(&channel_id) else {
                return;
            };
            if bucket.participants.remove(&user_id).is_none() {
                return;
            }
            let dto = Self::build_state(channel_id, bucket);
            if bucket.participants.is_empty() {
                channels.remove(&channel_id);
            }
            dto
        };

        gateway
            .broadcast_to_channel(
                pool,
                channel_id,
                GatewayServerEvent::VoiceChannelState(state_dto),
            )
            .await;
    }

    pub async fn update_media_state(
        &self,
        pool: &PgPool,
        gateway: &Arc<GatewayHub>,
        user_id: Uuid,
        data: VoiceChannelMediaStateData,
    ) {
        let state_dto = {
            let mut channels = self.channels.lock().await;
            let Some(bucket) = channels.get_mut(&data.channel_id) else {
                return;
            };
            let Some(p) = bucket.participants.get_mut(&user_id) else {
                return;
            };
            p.muted = data.muted;
            p.deafened = data.deafened;
            p.speaking = data.speaking;
            p.camera_on = data.camera_on;
            p.screen_sharing = data.screen_sharing;
            Self::build_state(data.channel_id, bucket)
        };

        gateway
            .broadcast_to_channel(
                pool,
                data.channel_id,
                GatewayServerEvent::VoiceChannelState(state_dto),
            )
            .await;
    }

    pub async fn list_community_states(&self, community_id: Uuid) -> Vec<VoiceChannelStateDto> {
        let channels = self.channels.lock().await;
        channels
            .iter()
            .filter(|(_, b)| b.community_id == community_id && !b.participants.is_empty())
            .map(|(cid, b)| Self::build_state(*cid, b))
            .collect()
    }

    pub async fn handle_user_disconnect(
        &self,
        pool: &PgPool,
        gateway: &Arc<GatewayHub>,
        user_id: Uuid,
    ) {
        let channel_ids: Vec<Uuid> = {
            let channels = self.channels.lock().await;
            channels
                .iter()
                .filter(|(_, b)| b.participants.contains_key(&user_id))
                .map(|(cid, _)| *cid)
                .collect()
        };
        for cid in channel_ids {
            self.leave_channel(pool, gateway, cid, user_id).await;
        }
    }
}

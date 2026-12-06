-- Phase 11: Attachments channel scoping & user notification preferences

ALTER TABLE attachments
    ADD COLUMN IF NOT EXISTS channel_id UUID REFERENCES channels(id) ON DELETE CASCADE;

CREATE INDEX IF NOT EXISTS idx_attachments_message ON attachments(message_id);
CREATE INDEX IF NOT EXISTS idx_attachments_channel ON attachments(channel_id);

CREATE TABLE IF NOT EXISTS user_notification_preferences (
    user_id                 UUID PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    desktop_notifications   BOOLEAN NOT NULL DEFAULT TRUE,
    notification_sounds     BOOLEAN NOT NULL DEFAULT TRUE,
    show_message_previews   BOOLEAN NOT NULL DEFAULT TRUE,
    mentions_only           BOOLEAN NOT NULL DEFAULT FALSE,
    muted_community_ids     UUID[] NOT NULL DEFAULT '{}',
    muted_channel_ids       UUID[] NOT NULL DEFAULT '{}',
    updated_at              TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

use serde::{Deserialize, Serialize};

/// Server-authoritative 64-bit RBAC permission bitmask.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[repr(transparent)]
pub struct Permissions(pub u64);

impl Permissions {
    pub const NONE: Self = Self(0);
    pub const ADMINISTRATOR: Self = Self(1 << 0);
    pub const MANAGE_SERVER: Self = Self(1 << 1);
    pub const MANAGE_CHANNELS: Self = Self(1 << 2);
    pub const MANAGE_ROLES: Self = Self(1 << 3);
    pub const MANAGE_MEMBERS: Self = Self(1 << 4);
    pub const CREATE_INVITE: Self = Self(1 << 5);
    pub const SEND_MESSAGES: Self = Self(1 << 6);
    pub const DELETE_MESSAGES: Self = Self(1 << 7);
    pub const EDIT_OWN_MESSAGES: Self = Self(1 << 8);
    pub const MANAGE_MESSAGES: Self = Self(1 << 9);
    pub const MENTION_EVERYONE: Self = Self(1 << 10);
    pub const CONNECT_VOICE: Self = Self(1 << 11);
    pub const SPEAK: Self = Self(1 << 12);
    pub const SHARE_SCREEN: Self = Self(1 << 13);
    pub const USE_CAMERA: Self = Self(1 << 14);
    pub const MUTE_MEMBERS: Self = Self(1 << 15);
    pub const DEAFEN_MEMBERS: Self = Self(1 << 16);
    pub const MOVE_MEMBERS: Self = Self(1 << 17);
    pub const ATTACH_FILES: Self = Self(1 << 18);

    pub const DEFAULT_MEMBER: Self = Self(
        Self::CREATE_INVITE.0
            | Self::SEND_MESSAGES.0
            | Self::EDIT_OWN_MESSAGES.0
            | Self::ATTACH_FILES.0
            | Self::CONNECT_VOICE.0
            | Self::SPEAK.0
            | Self::SHARE_SCREEN.0
            | Self::USE_CAMERA.0,
    );

    #[must_use]
    pub const fn from_bits(bits: u64) -> Self {
        Self(bits)
    }

    #[must_use]
    pub const fn bits(self) -> u64 {
        self.0
    }

    #[must_use]
    pub const fn to_i64_bits(self) -> i64 {
        i64::from_ne_bytes(self.0.to_ne_bytes())
    }

    #[must_use]
    pub const fn from_i64_bits(raw: i64) -> Self {
        Self(u64::from_ne_bytes(raw.to_ne_bytes()))
    }

    #[must_use]
    pub const fn contains(self, other: Self) -> bool {
        if (self.0 & Self::ADMINISTRATOR.0) != 0 {
            return true;
        }
        (self.0 & other.0) == other.0
    }

    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    #[must_use]
    pub const fn apply_overwrite(self, allow: Self, deny: Self) -> Self {
        if (self.0 & Self::ADMINISTRATOR.0) != 0 {
            return self;
        }
        Self((self.0 & !deny.0) | allow.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn administrator_bypasses_all_checks_and_overwrites() {
        let admin = Permissions::ADMINISTRATOR;
        assert!(admin.contains(Permissions::MANAGE_SERVER));
        assert!(admin.contains(Permissions::CONNECT_VOICE));
        assert!(Permissions::DEFAULT_MEMBER.contains(Permissions::SHARE_SCREEN));
        assert!(Permissions::DEFAULT_MEMBER.contains(Permissions::USE_CAMERA));

        let after_overwrite = admin.apply_overwrite(Permissions::NONE, Permissions::SEND_MESSAGES);
        assert!(after_overwrite.contains(Permissions::SEND_MESSAGES));
    }

    #[test]
    fn channel_overwrites_apply_deny_then_allow() {
        let base = Permissions::SEND_MESSAGES.union(Permissions::CONNECT_VOICE);
        let updated = base.apply_overwrite(Permissions::SPEAK, Permissions::SEND_MESSAGES);

        assert!(!updated.contains(Permissions::SEND_MESSAGES));
        assert!(updated.contains(Permissions::CONNECT_VOICE));
        assert!(updated.contains(Permissions::SPEAK));
    }
}

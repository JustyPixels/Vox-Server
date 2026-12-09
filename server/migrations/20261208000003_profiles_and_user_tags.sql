-- Vox v0.1.3: User profile banners, bios, Username#TAG identifiers, and default voice media permissions

ALTER TABLE users ADD COLUMN IF NOT EXISTS tag TEXT;
ALTER TABLE users ADD COLUMN IF NOT EXISTS banner_key TEXT;
ALTER TABLE users ADD COLUMN IF NOT EXISTS bio TEXT;

UPDATE users
SET tag = UPPER(SUBSTRING(MD5(id::text), 1, 4))
WHERE tag IS NULL OR BTRIM(tag) = '';

ALTER TABLE users ALTER COLUMN tag SET NOT NULL;
ALTER TABLE users ALTER COLUMN tag SET DEFAULT '0001';

ALTER TABLE users DROP CONSTRAINT IF EXISTS users_username_key;
CREATE UNIQUE INDEX IF NOT EXISTS idx_users_username_tag_unique
    ON users (LOWER(username), UPPER(tag));

-- Grant SHARE_SCREEN (1 << 13 = 8192) and USE_CAMERA (1 << 14 = 16384) to existing default @everyone roles
UPDATE roles
SET permissions = permissions | 8192 | 16384
WHERE is_default = TRUE;

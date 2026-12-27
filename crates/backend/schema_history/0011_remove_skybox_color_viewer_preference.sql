-- Drop the retired `skybox_color` value from every account's
-- `viewer_preferences` blob. The free-form background color was replaced by
-- the `skybox_mode` enum (sky/light/dark), so the old hex color is read by
-- nothing and only costs bytes.
--
-- Accounts without the key are left untouched, so this is safe to re-run.
UPDATE accounts
SET viewer_preferences = json_remove(viewer_preferences, '$.skybox_color')
WHERE json_valid(viewer_preferences)
  AND json_type(viewer_preferences, '$.skybox_color') IS NOT NULL;

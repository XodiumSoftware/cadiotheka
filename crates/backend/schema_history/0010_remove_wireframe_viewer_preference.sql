-- Drop the retired `wireframe` flag from every account's
-- `viewer_preferences` blob. Wireframe rendering is no longer a viewer
-- setting, so the key is read by nothing and only costs bytes.
--
-- Accounts without the key are left untouched, so this is safe to re-run.
UPDATE accounts
SET viewer_preferences = json_remove(viewer_preferences, '$.wireframe')
WHERE json_valid(viewer_preferences)
  AND json_type(viewer_preferences, '$.wireframe') IS NOT NULL;

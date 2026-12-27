-- Clears the snapshot tables before a fresh import, so refreshing staging is
-- repeatable instead of colliding on the primary keys of the previous snapshot.
--
-- Only the data tables are touched; `d1_migrations` is left alone so staging
-- keeps tracking its own migration history.

DELETE FROM project_versions;
DELETE FROM projects;
DELETE FROM tags;
DELETE FROM passkeys;
DELETE FROM account_providers;
DELETE FROM accounts;

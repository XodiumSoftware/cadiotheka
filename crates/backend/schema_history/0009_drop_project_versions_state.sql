-- Remove version maturity states. Versions are now published as soon as they
-- are uploaded, so the per-version `state` column is no longer read or written.
ALTER TABLE project_versions DROP COLUMN state;

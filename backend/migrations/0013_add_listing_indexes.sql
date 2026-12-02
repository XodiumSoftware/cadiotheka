-- Index the ordering columns behind the two public listings.
--
-- Both listings page with `ORDER BY <time column>, id LIMIT ?1 OFFSET ?2`, but
-- only account_providers and project_versions were indexed, so each uncached
-- page of the project or account listing sorted the whole table in a temporary
-- b-tree. Matching the index direction to the query lets the planner walk the
-- index and stop at the page boundary instead.
--
-- The account listing also reads each account's first provider through a
-- correlated subquery ordered by created_at. The existing
-- idx_account_providers_account_id covers only the filter, so widen it to a
-- compound (account_id, created_at) index to satisfy that ordering as well.
CREATE INDEX IF NOT EXISTS idx_projects_timestamp ON projects (timestamp DESC, id DESC);
CREATE INDEX IF NOT EXISTS idx_accounts_created_at ON accounts (created_at ASC, id ASC);
CREATE INDEX IF NOT EXISTS idx_account_providers_account_created ON account_providers (account_id, created_at);

-- The single-column index is now a prefix of the compound one above.
DROP INDEX IF EXISTS idx_account_providers_account_id;

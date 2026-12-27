-- Index the hot lookup and ordering paths.
--
-- The public project and account listings page with
-- `ORDER BY <time column>, id LIMIT ?1 OFFSET ?2`, but neither table had a
-- matching index, so each uncached page sorted the whole table in a temporary
-- b-tree. Matching the index direction to the query lets the planner walk the
-- index and stop at the page boundary instead.
--
-- The account listing also reads each account's first provider through a
-- correlated subquery ordered by created_at. A single-column account_id index
-- covers only the filter, so use a compound (account_id, created_at) index to
-- satisfy that ordering as well.
--
-- The last two indexes repeat what 0007 intended to add. They are included here
-- so a database whose index list does not match its schema converges in one
-- pass; every statement is idempotent, so databases that already have them are
-- unaffected.
CREATE INDEX IF NOT EXISTS idx_projects_timestamp ON projects (timestamp DESC, id DESC);
CREATE INDEX IF NOT EXISTS idx_accounts_created_at ON accounts (created_at ASC, id ASC);
CREATE INDEX IF NOT EXISTS idx_account_providers_account_created ON account_providers (account_id, created_at);

-- The single-column provider index is now a prefix of the compound one above.
DROP INDEX IF EXISTS idx_account_providers_account_id;

-- Backs per-project version lookups and the ON DELETE CASCADE from projects.
CREATE INDEX IF NOT EXISTS idx_project_versions_project_id ON project_versions (project_id);

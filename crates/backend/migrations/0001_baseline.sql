-- Cadiotheka D1 baseline.
--
-- This is the complete schema at the point the project adopted tracked
-- `wrangler d1 migrations`. Every statement is idempotent, so applying it to a
-- database that already has these tables is safe.
--
-- Databases that predate this baseline should first apply the pending files in
-- `crates/backend/migrations/history/` manually, then run `wrangler d1 migrations apply`
-- to record this baseline and pick up future migrations.

CREATE TABLE IF NOT EXISTS accounts (
    id TEXT PRIMARY KEY,
    username TEXT NOT NULL UNIQUE,
    display_name TEXT NOT NULL,
    email TEXT NOT NULL,
    role TEXT NOT NULL CHECK(role IN ('creator', 'admin')),
    bio TEXT NOT NULL DEFAULT '',
    avatar_url TEXT,
    created_at TEXT NOT NULL,
    verified INTEGER NOT NULL DEFAULT 0,
    viewer_preferences TEXT NOT NULL DEFAULT '{}'
);

CREATE INDEX IF NOT EXISTS idx_accounts_created_at ON accounts (created_at ASC, id ASC);

CREATE TABLE IF NOT EXISTS account_providers (
    account_id TEXT NOT NULL,
    provider TEXT NOT NULL,
    provider_id TEXT NOT NULL,
    created_at TEXT NOT NULL,
    PRIMARY KEY (provider, provider_id),
    FOREIGN KEY (account_id) REFERENCES accounts(id) ON DELETE CASCADE
);

-- Serves both the per-account provider lookup and its `ORDER BY created_at`.
CREATE INDEX IF NOT EXISTS idx_account_providers_account_created ON account_providers (account_id, created_at);

CREATE TABLE IF NOT EXISTS passkeys (
    id TEXT PRIMARY KEY,
    account_id TEXT NOT NULL,
    credential_id TEXT NOT NULL UNIQUE,
    public_key TEXT NOT NULL,
    sign_count INTEGER NOT NULL DEFAULT 0,
    transports TEXT NOT NULL DEFAULT '[]',
    name TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL,
    last_used_at TEXT,
    FOREIGN KEY (account_id) REFERENCES accounts(id) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_passkeys_account_id ON passkeys (account_id);

CREATE TABLE IF NOT EXISTS projects (
    id TEXT PRIMARY KEY,
    title TEXT NOT NULL,
    author TEXT NOT NULL,
    author_id TEXT NOT NULL,
    author_username TEXT NOT NULL,
    collaborator_ids TEXT NOT NULL DEFAULT '[]',
    tags TEXT NOT NULL DEFAULT '[]',
    draft INTEGER NOT NULL DEFAULT 0,
    downloads INTEGER NOT NULL DEFAULT 0,
    favorites TEXT NOT NULL DEFAULT '[]',
    timestamp TEXT NOT NULL
);

-- Matches the listing's `ORDER BY timestamp DESC, id DESC`.
CREATE INDEX IF NOT EXISTS idx_projects_timestamp ON projects (timestamp DESC, id DESC);

CREATE TABLE IF NOT EXISTS project_versions (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL,
    filename TEXT NOT NULL,
    ifc_key TEXT NOT NULL,
    created_at TEXT NOT NULL,
    file_size INTEGER NOT NULL DEFAULT 0,
    version TEXT NOT NULL DEFAULT '',
    downloads INTEGER NOT NULL DEFAULT 0,
    FOREIGN KEY (project_id) REFERENCES projects(id) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_project_versions_project_id ON project_versions (project_id);

-- User-created content tags.
--
-- Project rows store tag ids in their `tags` JSON array; this table supplies
-- the display label and badge colour for each id. The catalog starts empty and
-- grows as users create tags from the project editor.
CREATE TABLE IF NOT EXISTS tags (
    id TEXT PRIMARY KEY,
    label TEXT NOT NULL,
    color INTEGER NOT NULL,
    created_by TEXT,
    created_at TEXT
);

CREATE INDEX IF NOT EXISTS idx_tags_label ON tags (label COLLATE NOCASE);

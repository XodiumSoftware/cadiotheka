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

-- Scrubs a production D1 snapshot before the staging API serves it.
--
-- Staging is reachable from public preview deployments, so it must not expose
-- production PII or credentials. This runs on the staging database right after
-- the snapshot is imported, keeping the rules as plain, reviewable SQL rather
-- than rewriting the dump.
--
-- Applied by `just staging-refresh`, after `staging-import`.

-- Keep account rows so projects and tags still resolve, but strip the
-- identifying fields. A synthetic, unique address keeps the NOT NULL and
-- UNIQUE constraints satisfied without exposing a real one.
UPDATE accounts
SET email = 'scrubbed-' || id || '@example.invalid',
    display_name = username,
    bio = '',
    avatar_url = NULL;

-- A snapshot must not carry working credentials.
DELETE FROM passkeys;
DELETE FROM account_providers;

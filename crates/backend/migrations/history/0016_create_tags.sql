-- The hardcoded tag catalog is retired in favour of user-created tags.
-- Recreate the table empty and drop the ids project rows still reference, so
-- no project carries a tag the catalog cannot resolve.
DROP TABLE IF EXISTS tags;

CREATE TABLE tags (
    id TEXT PRIMARY KEY,
    label TEXT NOT NULL,
    color INTEGER NOT NULL,
    created_by TEXT,
    created_at TEXT
);

CREATE INDEX IF NOT EXISTS idx_tags_label ON tags (label COLLATE NOCASE);

UPDATE projects SET tags = '[]' WHERE tags <> '[]';

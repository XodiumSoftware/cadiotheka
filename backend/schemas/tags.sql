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

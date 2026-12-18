-- Track projects that have been created but not published. A draft is hidden
-- from every listing and detail view except for its owner and collaborators.
--
-- Stored as an integer, like `verified`, because D1 hands integers back as
-- numbers rather than booleans.

ALTER TABLE projects ADD COLUMN draft INTEGER NOT NULL DEFAULT 0;

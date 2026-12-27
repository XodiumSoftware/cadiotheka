---
name: add-schema
description: Add a new tracked D1 migration for the backend, name it consistently, and update deployment docs when needed.
---

# Add a backend migration

Use this skill when the user wants to add a new D1 migration under
`crates/backend/migrations/`.

## Steps

1. Ask the user for the change (e.g. a new `likes` table) if it isn't already
   clear from their request.
2. Find the highest numbered file in `crates/backend/migrations/` and create the next
   one, `crates/backend/migrations/NNNN_<description>.sql`.
    - **New table:** use `CREATE TABLE IF NOT EXISTS`.
    - **Change to an existing table:** use `ALTER TABLE` statements, following
      the existing migrations.
    - **Data-only change:** use an idempotent `UPDATE` or `DELETE`.
3. Write clean SQLite/D1-compatible SQL. Prefer:
    - `IF NOT EXISTS` on table and index creation.
    - `TEXT` for UUID/id fields.
    - `INTEGER` for booleans/flags with a `DEFAULT` value.
    - Foreign keys that reference existing tables.
    - Comments only where the intent is non-obvious.
4. Never edit `0001_baseline.sql` or a migration that may already have run;
   always add a new numbered file.
5. If the change adds a binding, environment variable, or deployment step,
   update `README.md` and `GUIDE.md`. Routine schema changes need no per-file
   command list because Wrangler tracks applied migrations.
6. Do **not** run wrangler or touch `wrangler.toml` unless the user explicitly
   asks.

## Naming convention

- Number files sequentially, for example `0002_add_project_license.sql`.
- Use `snake_case` descriptions that say what the migration does.
- Keep each file focused on one logical change.

## Example output

After adding a project license column:

```bash
crates/backend/migrations/0002_add_project_license.sql
```

Apply it with:

```bash
cd crates/backend
npx wrangler d1 migrations apply cadiotheka --local
```

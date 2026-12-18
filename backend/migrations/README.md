# D1 migrations

Cadiotheka uses Wrangler's tracked D1 migrations.

- `0001_baseline.sql` is the full schema at the point tracking began. It is
  idempotent, so running it against an existing database is safe.
- Add new changes as the next numbered file, for example
  `0002_add_project_license.sql`. Never edit a migration that may have run.
- Apply local migrations with `just migrate-local` or
  `npx wrangler d1 migrations apply cadiotheka --local`.
- Apply production migrations with `just migrate-remote` or
  `npx wrangler d1 migrations apply cadiotheka --remote`.

Databases created before this baseline have no `d1_migrations` history. Apply
the pending files in `schema_history/` manually once, then run the tracked
migration command so Wrangler records the baseline and future changes.

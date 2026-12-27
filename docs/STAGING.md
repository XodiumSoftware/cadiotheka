# Staging

Staging exists so pull-request previews can exercise the app against realistic
data without touching production. It is a second Worker (`cadiotheka-staging`)
with its own D1 database, KV namespace, R2 bucket and queue, kept fresh from a
scrubbed production snapshot.

## Why not read production directly

A D1 binding has no read-only mode: read replication only routes *reads* to
replicas and still forwards writes to the primary. The backend also writes
outside D1 on every auth path (OAuth state and passkey challenges live in KV,
uploads land in R2). Pointing staging at the production bindings would write to
production on the first login.

## One-time setup

Staging infrastructure is created once. On the Xodium account it already exists;
this section records how it was made for another account or a rebuild.

1. Create the staging resources:
   - `wrangler d1 create cadiotheka-staging`
   - `wrangler kv namespace create AUTH`
   - `wrangler r2 bucket create cadiotheka-staging-assets`
   - `wrangler queues create cadiotheka-staging-glb-conversion`
   - `wrangler queues create cadiotheka-staging-glb-conversion-dlq`
   Put the returned ids into `crates/backend/wrangler.staging.toml`.
2. Upload the Worker secrets. Staging keeps them in GitHub and the
   `deploy-staging` job pushes them on every deploy:
   - `STAGING_SESSION_SECRET`, `STAGING_GITHUB_CLIENT_ID`,
     `STAGING_GITHUB_CLIENT_SECRET`, `STAGING_GOOGLE_CLIENT_ID`,
     `STAGING_GOOGLE_CLIENT_SECRET`.
   Set them with `gh secret set <NAME>`; a value can be a placeholder while the
   matching OAuth app is not set up yet.
3. Point the staging API host (`api.staging.cadiotheka.com`) at the Worker with
   a custom domain or route.
4. Create the D1 tables with `just staging-migrate`.
5. Deploy by running the **Backend CI/CD** workflow from `main` with
   **Run workflow** (the `deploy-staging` job), or with `just staging-deploy`
   once the Worker secrets exist locally.

Worker secrets are write-only, so the deploy job pushes them rather than
reading them back. A secret whose GitHub value is empty is skipped, so staging
deploys before the OAuth apps exist; signing in stays broken until real OAuth
values and matching callback URLs are configured.

## Refreshing the data

```bash
just staging-refresh
```

That exports production, imports it into the staging database, then runs
`crates/backend/staging/scrub.sql` to blank emails, bios and avatars and to delete
passkeys and OAuth provider links. The export lands in
`crates/backend/staging/snapshot.sql`, which is git-ignored because it holds
production data until the scrub runs.

Run it on a schedule (nightly is the default) so previews see recent data.

## Project assets

The snapshot copies the `project_versions` rows but not the R2 objects they
point at. A preview whose viewer is empty is missing its IFC object rather than
broken: copy the object from `cadiotheka-assets` into
`cadiotheka-staging-assets` under the same `ifcs/` key.

## What staging refuses

`crates/backend/src/staging.rs` reads `CADIOTHEKA_STAGING` from `vars`. When set, the
Worker returns `403` for the writes a snapshot cannot safely absorb:

- account creation,
- passkey registration.

Everything else writes to the staging database and bucket, which the next
refresh replaces. Project uploads are allowed: they land in the staging R2
bucket, so testing the upload flow on a preview does not touch production.

## Previews

`.github/workflows/frontend.yml` builds pull requests with
`CADIOTHEKA_API_ORIGIN=https://api.staging.cadiotheka.com`, so a preview never
reads or writes production. Pushes and manual runs use the production API.

Staging passkeys and sessions are separate from production: the RP ID is
`staging.cadiotheka.com` and the session cookie is scoped to the staging host. A
passkey or login created on staging does not carry over to production, and the
reverse.

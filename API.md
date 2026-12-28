# Cadiotheka API

This document describes the HTTP endpoints exposed by `backend`.
`/data/*`, `/login/*`, and non-redirect `/auth/*` responses include CORS headers.
Trusted frontend origins receive credentialed CORS; other origins receive public,
non-credentialed CORS.

## Error format

Generic errors return JSON with a single `error` field:

```json
{ "error": "Not found" }
```

Validation errors for project creation/replacement/patching and tag creation return a field map:

```json
{ "errors": { "title": "Title must be 100 characters or fewer" } }
```

Unauthenticated requests to session-protected endpoints return `401` and
rate-limited endpoints return `429`, both with the same `{ "error": ... }`
shape. Unexpected failures return `500` with a generic message; internal
details are logged server-side and never exposed.

Rate limits are keyed by client IP and applied before the session check, so an
unauthenticated caller uses the same budget as an authenticated one. A request
that is within its limit but carries no valid session still gets `401`, not
`429`; the `429` is only returned once the per-IP budget is genuinely spent.

## CORS and origins

Credentialed responses are only exposed to trusted frontend origins: the
production hosts, the Xodium embedding site, `*.cadiotheka.pages.dev` previews,
and `http://localhost` or private-network HTTP origins during local development.
Public data remains readable by any origin without credentials.

State-changing requests (`POST`, `PUT`, `PATCH`, `DELETE`) are rejected with
`403` when the browser-supplied origin is not trusted, or when a browser sends
`Sec-Fetch-Site: cross-site` / `same-site` without an `Origin`. This protects
cookie-authenticated mutations such as favorites and logout from CSRF. Login
initiation (`/login/*`) is restricted the same way because it installs the
OAuth state cookie.

## Authentication

The backend uses signed session cookies. Include credentials on all
authenticated requests.

| Method | Path | Auth | Description |
| ------ | ---- | ---- | ----------- |
| GET | `/auth/session` | - | Returns `{ "authenticated": boolean }`; anonymous requests receive `false`, not 401. |
| GET | `/auth/me` | session | Returns `{ "account": <Account> }` or 401, including the private `email` and `viewer_preferences` fields omitted by public account endpoints. |
| PUT | `/auth/me` | session | Updates the current account. Body: `{ "bio"?: string, "viewer_preferences"?: string }`. Bio is limited to 160 characters, viewer preferences to 4096 bytes. |
| GET | `/auth/me/viewer-preferences` | session | Returns `{ "viewer_preferences": string }` for the current account. |
| POST | `/auth/logout` | - | Clears any current session and redirects to a safe `redirect_to` target. |
| GET | `/login/github` | - | Returns `{ "url": <OAuth URL> }` and sets the OAuth state cookie. Accepts `?redirect_to=...`. |
| GET | `/auth/github/callback` | - | GitHub OAuth callback. Sets the session cookie and redirects. |
| GET | `/login/google` | - | Returns `{ "url": <OAuth URL> }` and sets the OAuth state cookie. Accepts `?redirect_to=...`. |
| GET | `/auth/google/callback` | - | Google OAuth callback. Sets the session cookie and redirects. |
| POST | `/auth/passkey/register/begin` | session | Starts registration; returns WebAuthn credential-creation options. |
| POST | `/auth/passkey/register/finish` | session | Completes registration from the WebAuthn attestation payload, with an optional `name` of at most 64 characters. |
| POST | `/auth/passkey/login/begin` | - | Starts usernameless login; returns `{ "state": string, "options": <WebAuthn request options> }`. |
| POST | `/auth/passkey/login/finish` | - | Completes login from `state` plus the WebAuthn assertion; returns 200 with a session cookie and an empty body. |
| GET | `/auth/passkeys` | session | Returns `{ "passkeys": [...] }` for the current account. |
| DELETE | `/auth/passkeys/:id` | session | Deletes one of the current account's passkeys. |

`redirect_to` must be a relative path starting with `/` or an allowed origin.

When the frontend runs inside a frame (for example the live demo in the
xodium.org hero), it supplies its own absolute origin as `redirect_to`, so the
OAuth callback returns to Cadiotheka rather than the embedding site's origin.

## Accounts

Public account responses omit the private `email` and `viewer_preferences`
fields. `email` is returned only by `/auth/me`; viewer preferences are also
available from their dedicated session endpoint.

| Method | Path                               | Auth    | Description                                                                                                |
| ------ | ---------------------------------- | ------- | ---------------------------------------------------------------------------------------------------------- |
| GET    | `/data/accounts`                   | -       | List accounts (public fields only), oldest first. Accepts `?limit=` (default 100, max 500) and `?offset=`, or `?ids=a,b,c` for up to 100 specific ids. |
| POST   | `/data/accounts`                   | admin   | Create a new account.                                                                                      |
| GET    | `/data/accounts/:id`               | -       | Read a single account (public fields only).                                                                |
| PUT    | `/data/accounts/:id`               | admin   | Replace an account.                                                                                        |
| DELETE | `/data/accounts/:id`               | admin   | Delete an account.                                                                                         |
| GET    | `/auth/linked-providers`           | session | Returns `{ "providers": ["github", ...] }`.                                                                |
| DELETE | `/auth/linked-providers/:provider` | session | Unlink the given provider. The account's sole remaining provider cannot be unlinked.                       |

## Tags

Tags are user-created rows in the D1 `tags` table and form one global
catalog. Project rows store tag ids as JSON arrays; `/data/tags` supplies the
display label and badge colour. Labels are limited to 50 characters and normalize
to lowercase ASCII alphanumeric ids joined by single underscores. A name that
already exists resolves to the stored tag, and each project may carry at most 20
tags.

| Method | Path         | Auth    | Description                                                                                                                  |
| ------ | ------------ | ------- | ---------------------------------------------------------------------------------------------------------------------------- |
| GET    | `/data/tags` | -       | List up to 500 catalog entries, ordered by label. Returns `{id, label, color}` rows.                                                     |
| POST   | `/data/tags` | session | Create a tag from `{ "label": "3D Printing" }`. Returns the stored tag, reusing an existing tag with the same normalized id. |

## Projects

The server assigns `id`, `timestamp`, `downloads`, and `favorites` on creation
and preserves them on replacement; values for those fields in request bodies
are ignored. “Editor” below means the project author, a credited collaborator,
or an admin. Only the author or an admin may change `collaborator_ids`; on PUT,
an empty collaborator list preserves the existing one.

The project list accepts `limit` (default 100, max 500), `offset`, free-text `q`,
repeatable tag-id `tag`, author-username-prefix `author`, and account-id
`favorited_by` parameters. `sort`
accepts `newest`, `downloads`, or `favorites`; `order` accepts `asc`/`ascending`
or `desc`/`descending` (the default). A text query uses relevance ordering unless
`sort` is explicit. Responses include `X-Total-Count` with the filtered row count.
Anonymous listings contain published projects; signed-in authors and collaborators
also see their own drafts.

| Method | Path                                      | Auth                | Description                                                                                                                                                                          |
| ------ | ----------------------------------------- | ------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| GET    | `/data/projects`                          | -                   | List projects, newest first by default; supports the filters above.                                                                                                                        |
| POST   | `/data/projects`                          | session             | Create a project. Returns the created project.                                                                                                                                       |
| GET    | `/data/projects/:id`                      | -                   | Read a single project.                                                                                                                                                               |
| PUT    | `/data/projects/:id`                      | session editor      | Replace a project's editable fields.                                                                                                                                                     |
| PATCH  | `/data/projects/:id`                      | session editor      | Partially update `title`, `tags`, `collaborator_ids`, or `draft`; publishing a draft requires an uploaded IFC version.                                                                   |
| DELETE | `/data/projects/:id`                      | session editor      | Delete a project, its versions, and their stored IFC/GLB assets.                                                                                                                           |
| POST   | `/data/projects/:id/favorites`            | session             | Toggle favorite status for the current user. Returns the updated project.                                                                                                            |
| POST   | `/data/projects/:id/downloads`            | -                   | Increment the project's download counter and return the updated project.                                                                                                             |
| POST   | `/data/projects/:id/ifc`                  | session editor      | Upload an IFC model (`multipart/form-data`, field `ifc`; optional field `version`, default `1.0.0`). The version is published immediately.                                           |
| DELETE | `/data/projects/:id/ifc`                  | session editor      | Delete all IFC versions of the project. Returns `{ "deleted": true }`.                                                                                                               |
| GET    | `/data/projects/:id/versions`             | -                   | List the project's versions, newest first.                                                                                                                                           |
| DELETE | `/data/projects/:id/versions/:version_id` | session editor      | Delete a single version.                                                                                                                                                             |
| PATCH  | `/data/projects/:id/versions/:version_id` | session editor      | Update `filename` and/or `version`; returns both fields, with `null` for an unchanged one. Filenames must retain `.ifc` and be at most 100 characters; version labels are at most 32.                 |
| GET    | `/data/projects/:id/glb`                  | -                   | Serve the converted GLB (`model/gltf-binary`), optionally selecting `?version_id=`. Converts on demand when not cached; returns 413/422 when conversion is refused.                 |
| POST   | `/data/projects/:id/glb`                  | session editor      | Convert the latest IFC version to GLB. Returns `{ "status": "ready" }`, 422 when the model has no renderable geometry or the exporter refuses it, and 413 when one GLB would exceed 4 GiB. |
| GET    | `/data/projects/:id/glb-metadata`         | -                   | Serve per-primitive metadata (JSON) for the latest or `?version_id=` selected GLB: express id, GlobalId, name, IFC type, and IFC material names.                                    |
| GET    | `/data/ifcs/:version_id/:filename`        | -                   | Increment the version's download counter and 302 redirect to the public R2 object (`ASSET_ORIGIN`). The frontend uses this route for downloads; direct asset links bypass the count. |

### Project payload limits

| Field              | Limit                                         |
| ------------------ | --------------------------------------------- |
| `title`            | 100 characters                                |
| `collaborator_ids` | 50 account ids                                |
| `tags`             | 20 catalog ids                                |
| IFC upload         | 25 MiB, `.ifc` extension, at most one object |

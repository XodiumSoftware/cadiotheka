# Cadiotheka API

This document describes the HTTP endpoints exposed by `backend`.
All `/data/*`, `/login/*`, and `/auth/*` JSON responses include CORS headers for
trusted frontend origins.

## Error format

Generic errors return JSON with a single `error` field:

```json
{ "error": "Not found" }
```

Validation errors for project creation/replacement return a field map:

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

| Method | Path                          | Auth    | Description                                                                                                                                           |
| ------ | ----------------------------- | ------- | ----------------------------------------------------------------------------------------------------------------------------------------------------- |
| GET    | `/auth/me`                    | session | Returns `{ "account": <Account> }` or 401. The only endpoint that includes the account's private `email` and `viewer_preferences` fields.             |
| PUT    | `/auth/me`                    | session | Updates the current account. Body: `{ "bio"?: string, "viewer_preferences"?: string }`. Bio is limited to 160 characters, viewer preferences to 4096. |
| GET    | `/auth/me/viewer-preferences` | session | Returns `{ "viewer_preferences": string }` for the current account.                                                                                   |
| POST   | `/auth/logout`                | session | Clears the session and redirects safely.                                                                                                              |
| GET    | `/login/github`               | -       | Returns `{ "url": <OAuth URL> }`. Accepts `?redirect_to=...`.                                                                                         |
| GET    | `/auth/github/callback`       | -       | GitHub OAuth callback. Sets session cookie.                                                                                                           |
| GET    | `/login/google`               | -       | Returns `{ "url": <OAuth URL> }`. Accepts `?redirect_to=...`.                                                                                         |
| GET    | `/auth/google/callback`       | -       | Google OAuth callback. Sets session cookie.                                                                                                           |

`redirect_to` must be a relative path starting with `/` or an allowed origin.

When the frontend runs inside a frame (for example the live demo in the
xodium.org hero), it starts OAuth against its own absolute origin instead of a
relative path, because the top-level context belongs to the embedding site. The
flow therefore leaves the frame and completes on the top-level page.

## Accounts

Public account responses omit the private `email` and `viewer_preferences`
fields; they are only included in `/auth/me` for the account owner.

| Method | Path                               | Auth    | Description                                                                                                |
| ------ | ---------------------------------- | ------- | ---------------------------------------------------------------------------------------------------------- |
| GET    | `/data/accounts`                   | -       | List accounts (public fields only), oldest first. Accepts `?limit=` (default 100, max 500) and `?offset=`. |
| POST   | `/data/accounts`                   | admin   | Create a new account.                                                                                      |
| GET    | `/data/accounts/:id`               | -       | Read a single account (public fields only).                                                                |
| PUT    | `/data/accounts/:id`               | admin   | Replace an account.                                                                                        |
| DELETE | `/data/accounts/:id`               | admin   | Delete an account.                                                                                         |
| GET    | `/auth/linked-providers`           | session | Returns `{ "providers": ["github", ...] }`.                                                                |
| DELETE | `/auth/linked-providers/:provider` | session | Unlink the given provider. The account's sole remaining provider cannot be unlinked.                       |

## Tags

Tags are user-created rows in the D1 `tags` table and form one global
catalog. Project rows store tag ids as JSON arrays; `/data/tags` supplies the
display label and badge colour. Names normalize to lowercase ids (letters,
numbers, and underscores), a name that already exists resolves to the stored
tag, and each project may carry at most 20 tags.

| Method | Path         | Auth    | Description                                                                                                                  |
| ------ | ------------ | ------- | ---------------------------------------------------------------------------------------------------------------------------- |
| GET    | `/data/tags` | -       | List the tag catalog, ordered by label. Returns `{id, label, color}` rows.                                                   |
| POST   | `/data/tags` | session | Create a tag from `{ "label": "3D Printing" }`. Returns the stored tag, reusing an existing tag with the same normalized id. |

## Projects

The server assigns `id`, `timestamp`, `downloads`, and `favorites` on creation
and preserves them on replacement; values for those fields in request bodies
are ignored.

| Method | Path                                      | Auth                | Description                                                                                                                                                                          |
| ------ | ----------------------------------------- | ------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| GET    | `/data/projects`                          | -                   | List projects, newest first. Accepts `?limit=` (default 100, max 500) and `?offset=`.                                                                                                |
| POST   | `/data/projects`                          | session             | Create a project. Returns the created project.                                                                                                                                       |
| GET    | `/data/projects/:id`                      | -                   | Read a single project.                                                                                                                                                               |
| PUT    | `/data/projects/:id`                      | session owner/admin | Replace a project's editable fields.                                                                                                                                                 |
| PATCH  | `/data/projects/:id`                      | session owner/admin | Partially update a project (`title`, `tags`, `collaborator_ids`, `draft`).                                                                                                           |
| DELETE | `/data/projects/:id`                      | session owner/admin | Delete a project, its versions, and their stored IFC/GLB assets.                                                                                                                     |
| POST   | `/data/projects/:id/favorites`            | session             | Toggle favorite status for the current user. Returns the updated project.                                                                                                            |
| POST   | `/data/projects/:id/downloads`            | -                   | Increment the project's download counter and return the updated project.                                                                                                             |
| POST   | `/data/projects/:id/ifc`                  | session owner/admin | Upload an IFC model (`multipart/form-data`, field `ifc`; optional field `version`, default `1.0.0`). The version is published immediately.                                           |
| DELETE | `/data/projects/:id/ifc`                  | session owner/admin | Delete all IFC versions of the project. Returns `{ "deleted": true }`.                                                                                                               |
| GET    | `/data/projects/:id/versions`             | -                   | List the project's versions, newest first.                                                                                                                                           |
| DELETE | `/data/projects/:id/versions/:version_id` | session owner/admin | Delete a single version.                                                                                                                                                             |
| GET    | `/data/projects/:id/glb`                  | -                   | Serve the project's converted GLB (`model/gltf-binary`). Converts on demand when not cached; returns the same 413/422 refusals as the POST when the conversion is refused.               |
| POST   | `/data/projects/:id/glb`                  | session owner/admin | Convert the latest IFC version to GLB. Returns `{ "status": "ready" }`, 422 when the model has no renderable geometry or the exporter refuses it, and 413 when one GLB would exceed 4 GiB. |
| GET    | `/data/projects/:id/glb-metadata`         | -                   | Serve per-primitive metadata (JSON) mapping GLB primitives to IFC entities: express id, GlobalId, name, IFC type, and IFC material names.                                            |
| GET    | `/data/ifcs/:version_id/:filename`        | -                   | Increment the version's download counter and 302 redirect to the public R2 object (`ASSET_ORIGIN`). The frontend uses this route for downloads; direct asset links bypass the count. |

### Project payload limits

| Field              | Limit                                         |
| ------------------ | --------------------------------------------- |
| `title`            | 100 characters                                |
| `collaborator_ids` | 50 account ids                                |
| `tags`             | 20 catalog ids                                |
| IFC upload         | 25 MiB, `.ifc` extension, one object per file |

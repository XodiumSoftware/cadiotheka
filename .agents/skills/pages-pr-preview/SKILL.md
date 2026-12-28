---
name: pages-pr-preview
description: Enable per-pull-request Cloudflare Pages preview deployments from an existing GitHub Actions workflow that already deploys with `wrangler pages deploy` (direct upload). Use when asked to add preview URLs, PR previews, or "deploy each PR" to a CI-driven Pages project without adopting Cloudflare's git integration.
---

# Add PR preview deployments to a CI-deployed Cloudflare Pages project

Use this when a project deploys to Cloudflare Pages with **direct upload**
(`wrangler pages deploy` / `cloudflare/wrangler-action`) from GitHub Actions, and
the user wants a preview URL per pull request **without** connecting the repo to
Cloudflare's git integration.

The whole change is in the deploy job. Do not rewrite other jobs.

## Before editing

Confirm the current shape. You need to know:

1. **Does the deploy run on PRs?** Look at the deploy job's `if:`. A common and
   correct-before-this-skill state is `github.event_name == 'push'` only — that is
   what this skill fixes. If it already mentions `pull_request`, stop and explain
   that previews should already exist; check "Why a PR deploy may still not run".
2. **How the branch is passed.** Most workflows use
   `--branch=${{ github.ref_name }}`. That value decides production-vs-preview, so
   it must change too.
3. **What the production branch is.** Anything else is a preview. Confirm it; do
   not assume `main`.
4. **Where `CLOUDFLARE_API_TOKEN` / `CLOUDFLARE_ACCOUNT_ID` live.** Repository,
   organization, and environment secrets all work on `pull_request`. If the deploy
   names a per-branch `environment:`, note that a PR run needs a *different*
   environment name (see below).

## The change

Edit **only** the deploy job. Three values change together:

```yaml
  deploy:
    name: Deploy
    if: |
      (github.event_name == 'push' || github.event_name == 'pull_request') &&
      !contains(github.event.head_commit.message, '[ci-skip]') &&
      !contains(github.event.pull_request.title, '[ci-skip]')
    environment:
      name: "${{ github.event_name == 'pull_request' && format('pr-{0}', github.event.number) || github.ref_name }}"
    steps:
      # ... unchanged ...
      - name: Deploy to Cloudflare Pages
        uses: cloudflare/wrangler-action@<pinned-sha> # vX.Y.Z
        with:
          apiToken: ${{ secrets.CLOUDFLARE_API_TOKEN }}
          accountId: ${{ secrets.CLOUDFLARE_ACCOUNT_ID }}
          command: pages deploy <dist-dir> --project-name=<project> --branch=${{ github.event_name == 'pull_request' && format('pr-{0}', github.event.number) || github.ref_name }} --commit-dirty=true
```

### Why `pr-<number>` and not the branch name

Pages lowercases a branch alias and replaces every non-alphanumeric character
with a hyphen, so `feat/my-thing` becomes `feat-my-thing`. That is lossy, and it
puts a slash in the `environment:` name when the raw branch is used, which GitHub
rejects in some setups. `pr-<number>` is unique, stable for the PR's life, and
safe in both fields. Use the **same expression** for `--branch` and
`environment.name` so every push updates one alias.

## Method — this matters

- **Make the smallest possible edit.** Do a targeted text replacement on the
  deploy job. If you find yourself rewriting the whole file, stop: you will
  silently drop pinned action SHAs, tool installs (`cargo-binstall`, etc.), gates
  like `cargo-deny`/machete, `fetch-depth: 0`, or `working-directory:` overrides
  that other jobs depend on. Those are invisible in a passing run until they
  matter.
- **Diff before committing.** `git diff <workflow>` must show only the intended
  lines. If it removes or reorders steps you did not mean to touch, revert with
  `git checkout -- <workflow>` and redo it.
- **Validate the YAML parses** before pushing, e.g.
  `npx --yes js-yaml <workflow>.yml > /dev/null`.
- **Verify by observing a real run**, not by reading YAML. See below.

## Verify

1. Push to a branch that has an open PR.
2. `gh run watch <id> --repo <owner>/<repo> --exit-status`.
3. The wrangler step output must contain both:
   - `✨ Deployment complete! Take a peek over at https://<hash>.<project>.pages.dev`
   - `✨ Deployment alias URL: https://pr-<number>.<project>.pages.dev`
   Report the **alias**; the hash rotates every push.
4. Confirm it serves and keeps its headers:
   `curl -sS -I https://pr-<number>.<project>.pages.dev` → expect `200` plus the
   project's security headers. For apps needing cross-origin isolation, check
   `cross-origin-embedder-policy` and `cross-origin-opener-policy` are present.

## Report to the user

- The alias URL, e.g. `https://pr-116.cadiotheka.pages.dev`.
- That the run's event was `pull_request`.
- Every caveat below.

## Caveats to state every time

- **Check the preview's API origin.** A preview is usually the frontend only.
  This repository's PR previews use an empty origin and have no backend, so
  same-origin API requests fail. A preview pointed at the production API instead
  can read or mutate real data. State which case applies rather than assuming
  either one.
- **CSP / `connect-src`.** A non-production API on another host must be allowed
  in the site's Content-Security-Policy and in any backend origin allowlist.
- **Origin-bound auth** (passkeys/WebAuthn, OAuth redirect allowlists) needs the
  `*.pages.dev` preview host registered as a valid RP ID / redirect origin. Check
  the codebase's allowlist; do not assume.
- **Public by default.** `*.pages.dev` previews are publicly reachable.
  Recommend Pages → Settings → Enable access policy (Cloudflare Access).
- **Fork PRs never get this.** Secrets are unavailable to `pull_request` from
  forks, so the deploy is skipped or fails. That is expected.
- **Cost/time.** This adds a full build to every PR push. If too slow, gate on a
  label or `paths` filter rather than removing the job.

## Why a PR deploy may still not run

Check in this order:

1. The job's `if:` still excludes `pull_request`.
2. A `paths` filter at the workflow `on:` level means the workflow never triggers
   for that PR's changed files.
3. A `needs:` dependency was skipped, so `deploy` never starts.
4. For `pull_request`, GitHub evaluates the workflow from the **base branch**, so
   a change to `on:`/`if:` may need to land (or be on the base) before it takes
   effect.
5. A secret is missing in the `environment:` the run resolved to.

## When the user wants zero CI involvement

The alternative is Pages **git integration** (dashboard → connect repo;
Cloudflare then builds, publishes a PR preview, and posts a check run). It is
mutually exclusive with direct upload per project, so adopting it means either
moving production to git integration or creating a **second** Pages project for
previews. State both costs; never silently switch a working production pipeline.

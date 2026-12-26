---
name: github-devops-and-deployment
description: Maintain CI, branch rules, releases and hosting for the browser build. Use for changes in .github, release work or any deployment.
---

# GitHub DevOps and deployment

## 1. Skill name

`github-devops-and-deployment`

## 2. Description

Maintain CI, branch rules, releases and hosting for the browser build. Use for changes in .github, release work or any deployment.

## 3. Scope

In scope:

- GitHub Actions workflows and caching.
- Tags, releases and changelogs.
- Static hosting of the WASM build and rollback.

Out of scope: application code, apart from build configuration.

## 4. Required technical knowledge

- Workflow syntax, permissions and secrets.
- `wasm-pack` output and static hosting headers.
- Semantic versioning and Conventional Commits.

## 5. Workflow

1. Run the same commands locally before you change the workflow.
2. Edit the workflow with the least permissions that work.
3. Push to a branch and read the actual run result.
4. For a deployment, open the public URL and check the version and console.
5. Record the released commit and how to roll back.

## 6. Engineering standards

- Workflows declare `permissions` and a timeout.
- Cargo commands in CI use `--locked`.
- Secrets come from GitHub Actions secrets and never reach pull requests from forks.
- Pin third-party actions to a commit in any job that can write or read secrets.
- Never report a deployment as successful before its URL has been checked.

## 7. Testing requirements

- CI covers format, lint, tests, minimum Rust version and the WASM build.
- The WASM job checks that its output files exist.
- Rollback is tried before the first public release.

## 8. Common failure cases

| Symptom | Cause and fix |
| --- | --- |
| CI fails without a code change | A new stable Rust added a lint. Fix the lint or pin the toolchain deliberately. |
| The deployed page is blank | Asset paths are absolute, or `pkg` was not uploaded. |
| `Incorrect response MIME type` warning | The host does not serve `.wasm` as `application/wasm`. |
| Players see an old version | Caching. Use hashed file names, and a short lifetime for the HTML. |

## 9. Integration rules

- Changes to required checks are announced in the pull request.
- A higher minimum Rust version is changed in `Cargo.toml`, CI and the README together.
- `pages.yml` deploys `main` to GitHub Pages. Pull requests only build.

## 10. Quality checklist

- [ ] The workflow run was observed and passed.
- [ ] Permissions are minimal.
- [ ] No secret appears in code or logs.
- [ ] The release can be traced to a commit.
- [ ] The deployed URL was opened and checked.

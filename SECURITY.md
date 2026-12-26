# Security policy

## Supported versions

AIR DOMINION has no release yet. Fixes are made on `main` only.

## Report a vulnerability

Do not describe a vulnerability in a public issue.

1. Open the repository's **Security** tab and choose **Report a vulnerability**.
2. If that option is missing, open an issue titled "Security contact request" with no technical details. A maintainer will arrange a private channel.

Include the affected commit, the browser and operating system, steps to reproduce, and the impact you expect.

## In scope

- Code execution, data exposure or sandbox escape caused by this project's code.
- Malformed assets or input that crash the page or exhaust memory.
- Cross-site scripting in the web shell.
- Weaknesses in the CI workflow or dependencies as used here.

Report flaws in a browser or GPU driver to its vendor. Tell us as well if the game can avoid triggering them.

## Rules for contributors

### Secrets

- Never commit credentials, tokens, private keys or `.env` files.
- Everything in the WASM module, the JavaScript and the shaders is public. Never put a secret there.
- Store CI credentials in GitHub Actions secrets, and never print them.
- If a secret is committed, revoke it first and clean the history second.

### WebAssembly and JavaScript

- Treat URL parameters, storage, network messages and asset files as untrusted. Validate them at the boundary.
- Check lengths and indices before you use them. A panic stops the game.
- Insert text with `textContent`. Do not build HTML from data.
- `unsafe` Rust is forbidden by the workspace lints.

### Graphics

- Validate mesh indices, texture sizes and buffer sizes before upload, and respect the device limits.
- Handle a lost WebGL context or GPU device. Do not retry in a tight loop.
- Adapter details can identify a user. Show them locally, and do not collect them without consent.

### Dependencies and CI

- Commit `Cargo.lock` and build with `--locked`.
- Review the license and maintenance state of a dependency before you add it.
- Give workflows the least permissions they need; the default here is `contents: read`.
- Do not run untrusted pull request code in a job that can read secrets.

# Contributing to AIR DOMINION

## Workflow

1. Create a branch from `main`, named after the change: `feat/radar-scan`, `fix/roll-sign`.
2. Read the skill for the area you are changing in [.agents/skills](.agents/skills).
3. Make one logical change, with tests.
4. Run the checks below.
5. Open a pull request that says what changed, why, and how you verified it.

`main` must always build and pass its tests.

## Checks

```sh
cargo fmt --all
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

If you touched `web-bindings` or a dependency, also build for the browser:

```sh
cargo clippy -p web-bindings --target wasm32-unknown-unknown --locked -- -D warnings
wasm-pack build crates/web-bindings --target web --out-dir ../../web/pkg --release
```

## Commit messages

Use [Conventional Commits](https://www.conventionalcommits.org):

```text
<type>(<scope>): <imperative summary>
```

- **Types:** `feat`, `fix`, `perf`, `refactor`, `test`, `docs`, `build`, `ci`, `chore`.
- **Scope:** a crate name, or `repo`, `skills`, `web`, `deps`.
- **Breaking changes:** add `!` after the scope and a `BREAKING CHANGE:` footer that explains the migration.

Example: `fix(flight-model): correct the moment sign for offset forces`.

## Rust standards

- Use SI units and radians inside the simulation. Convert to pilot units only in `ui`.
- State the coordinate frame of every vector in its name or documentation.
- Return a typed error for input that can be wrong. Keep `unwrap` and `expect` to tests and to cases that cannot fail.
- `unsafe` is forbidden across the workspace. Propose an exception in its own pull request.
- Document every public item. Explain constraints and units, not the obvious.
- Add dependencies to `[workspace.dependencies]`, enable only the features you need, and commit `Cargo.lock`.
- Do not allocate in per-step or per-draw code without a measurement that justifies it.

## WGSL standards

- Keep shaders in `crates/renderer/shaders` as `.wgsl` files.
- Give every uniform struct a matching `#[repr(C)]` Rust type, and test that their sizes agree.
- Validate every shader with `naga` in a unit test.
- Assume reversed-Z depth: clear to `0.0` and compare with `Greater`.
- Name constants and state their units.

## Pull request checklist

- [ ] The change does one thing, and the title is a Conventional Commit.
- [ ] Formatting, Clippy and tests pass locally.
- [ ] New behaviour has a test that fails without the change.
- [ ] Changes to shared interfaces are reflected in `AGENTS.md` and `docs/ARCHITECTURE.md`.
- [ ] The description reports only results that were observed.
- [ ] No secrets, generated files or assets of unknown license are included.

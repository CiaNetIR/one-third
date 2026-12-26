---
name: game-testing-and-qa
description: Plan and write unit, integration, simulation, visual and browser tests, and report defects. Use when adding tests, checking a phase or reproducing a bug.
---

# Game testing and QA

## 1. Skill name

`game-testing-and-qa`

## 2. Description

Plan and write unit, integration, simulation, visual and browser tests, and report defects. Use when adding tests, checking a phase or reproducing a bug.

## 3. Scope

In scope:

- The `tests` crate and unit tests in each crate.
- Headless simulation runs and regression scenarios.
- Browser checks, bug reports and release checks.

Out of scope: fixing the defect, which belongs to the crate's owner.

## 4. Required technical knowledge

- Cargo test targets and fixtures.
- Floating-point tolerances and property-based thinking.
- Browser automation and software WebGPU adapters.

## 5. Workflow

1. Turn the requirement into an observable result.
2. Choose the cheapest level that can prove it: unit, integration, then browser.
3. Write the test and see it fail for the right reason.
4. Make it pass, then run the whole workspace.
5. Report the commands and results exactly as observed.

## 6. Engineering standards

- Tests are deterministic: fixed timestep, fixed seed, no clock and no network.
- Tolerances are explicit and come from the numerical method.
- Shared fixtures live in `tests/src/lib.rs`.
- Never weaken or skip a test to make CI pass.
- State what was not tested.

## 7. Testing requirements

- A bug fix includes a test that fails without the fix.
- Each trait implementation is tested through the public interface.
- Check every visual change in a real browser, at desktop and phone size, with no console errors.

## 8. Common failure cases

| Symptom | Cause and fix |
| --- | --- |
| A test passes alone and fails in the suite | It shares state. Give each test its own fixture. |
| A test fails on another machine | The tolerance is too tight, or it depends on exact floating-point results. |
| Tests pass but the game is broken | The wiring is untested. Add an integration or browser test. |
| A new test file never runs | It is not listed in `tests/Cargo.toml`. Add a `[[test]]` entry. |

## 9. Integration rules

- Use `NullRenderer` and `NullAudioEngine` for headless runs.
- Test public APIs; do not make items public only for tests.
- A bug report names the commit, browser, steps, expected result and actual result.

## 10. Quality checklist

- [ ] The test would fail if the behaviour broke.
- [ ] It ran, and its result was observed.
- [ ] Failure messages show expected and actual values.
- [ ] The suite stays fast enough to run before every commit.

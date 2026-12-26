---
name: performance-optimization
description: Measure and improve frame time, memory, load time and WASM size. Use when a budget is missed or before accepting a costly feature.
---

# Performance optimisation

## 1. Skill name

`performance-optimization`

## 2. Description

Measure and improve frame time, memory, load time and WASM size. Use when a budget is missed or before accepting a costly feature.

## 3. Scope

In scope:

- CPU, GPU and memory profiling.
- Budgets for frame time, download and memory.
- WASM size and startup time.

Out of scope: changes to behaviour or fidelity, which need the owner's agreement.

## 4. Required technical knowledge

- Browser profilers and WebGPU timestamp queries.
- Cache-friendly data layouts and allocation patterns.
- Frame-time percentiles and statistical noise.

## 5. Workflow

1. Reproduce the problem in a fixed, repeatable scene.
2. Record a baseline with hardware, browser and build profile.
3. Find the largest cost with a profiler.
4. Change one thing and measure again under the same conditions.
5. Keep the change only if the gain exceeds the noise; report both numbers.

## 6. Engineering standards

- Always measure release builds.
- Report median and 99th percentile frame time, not average frames per second.
- At 60 Hz a frame has 16.7 ms in total. Agree each subsystem's share before you optimise.
- Avoid heap allocation in per-step and per-draw code.
- Prefer a better algorithm to low-level tuning.

## 7. Testing requirements

- Behaviour tests pass before and after.
- Hot functions have a benchmark that others can run.
- A 30-minute soak test shows no steady memory growth.

## 8. Common failure cases

| Symptom | Cause and fix |
| --- | --- |
| The benchmark improves but the game does not | The code was not the bottleneck. Profile the whole frame. |
| Regular short stutters | Allocation, garbage collection in JavaScript, or pipeline creation. Look at the longest frames. |
| Results differ between runs | Power saving or heat. Fix the conditions and repeat. |
| The WASM file grows suddenly | A dependency or generic code was added. Inspect it with a size profiler. |

## 9. Integration rules

- Owners approve changes inside their crate.
- Any loss of fidelity is stated and agreed.
- Record budgets and results in `docs/`.

## 10. Quality checklist

- [ ] Baseline and result are given with their conditions.
- [ ] The gain is larger than the measured noise.
- [ ] All tests pass.
- [ ] Unusual code has a comment that explains why it is fast.

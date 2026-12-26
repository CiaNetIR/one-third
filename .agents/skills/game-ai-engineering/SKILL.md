---
name: game-ai-engineering
description: Build AI pilots that fly, fight and cooperate through the same interfaces as the player. Use for autopilots, manoeuvre selection, tactics or difficulty settings.
---

# Game AI engineering

## 1. Skill name

`game-ai-engineering`

## 2. Description

Build AI pilots that fly, fight and cooperate through the same interfaces as the player. Use for autopilots, manoeuvre selection, tactics or difficulty settings.

## 3. Scope

In scope:

- Attitude and flight-path autopilots.
- Tactical decisions, manoeuvres and formation flying.
- Difficulty settings and AI debugging tools.

Out of scope: weapon rules and the flight model itself.

## 4. Required technical knowledge

- Feedback control with rate limits and anti-windup.
- Behaviour trees, state machines and utility scoring.
- Energy management and basic fighter manoeuvres.

## 5. Workflow

1. Define what the AI can sense and which decision is needed.
2. Build the lowest layer first: hold attitude, then follow a path, then fight.
3. Implement decisions as a function of perceived state and memory.
4. Run many seeded headless engagements and review the statistics.
5. Record the reason for each decision so that it can be inspected.

## 6. Engineering standards

- Output is `ControlInputs`; the AI never edits aircraft state.
- Input is limited to sensors, tracks and simulated sight.
- Decide at a low, staggered rate and control at the simulation rate.
- Difficulty changes reaction time, accuracy and judgement, not physics.
- Use a seeded generator so that a run can be repeated.

## 7. Testing requirements

- Autopilots settle on a target without lasting oscillation.
- The AI avoids the ground from a set of dive conditions.
- The same seed on the same build gives the same result.
- The AI does not react to a target that it cannot sense.

## 8. Common failure cases

| Symptom | Cause and fix |
| --- | --- |
| The AI flies into the ground | Ground avoidance has a lower priority than attack. Make it an override. |
| It switches rapidly between two decisions | Add a commitment time or hysteresis. |
| It seems to cheat | It reads true state. Route everything through perception. |
| Control surfaces oscillate | The gains ignore dynamic pressure. Schedule them by airspeed. |

## 9. Integration rules

- Use the public traits of `aircraft-systems` and `combat`.
- AI code lives in a module of `combat` until its size justifies a crate; the Engine Architect decides.
- Keep its cost within the budget set in `performance-optimization`.

## 10. Quality checklist

- [ ] The AI obeys the same limits as the player.
- [ ] Ground avoidance always wins.
- [ ] Results come from a stated number of seeded runs.
- [ ] Decisions can be inspected in a debug view.

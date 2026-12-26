---
name: aircraft-systems-simulation
description: Simulate engines, fuel, electrical power, hydraulics, avionics and radar, including failures. Use for work in the aircraft-systems crate.
---

# Aircraft systems simulation

## 1. Skill name

`aircraft-systems-simulation`

## 2. Description

Simulate engines, fuel, electrical power, hydraulics, avionics and radar, including failures. Use for work in the aircraft-systems crate.

## 3. Scope

In scope:

- Implementations of the traits in `aircraft-systems`.
- Dependencies and failure propagation between systems.
- Radar detection and sensor noise.

Out of scope: weapon rules (`combat-gameplay-engineering`) and display layout (`game-ui-ux-engineering`).

## 4. Required technical knowledge

- Turbofan spool dynamics, afterburner and fuel flow.
- Electrical buses and hydraulic actuators at block-diagram level.
- The radar range equation, field of regard, notching and clutter.

## 5. Workflow

1. Draw the inputs, outputs and failure modes of the system.
2. Model steady state first, then the lag between states.
3. Connect it to power, fuel or hydraulics through values, not references.
4. Inject each failure and confirm the consequence.
5. Publish the result in `SystemsSnapshot`.

## 6. Engineering standards

- Use first-order lags with a named time constant instead of instant changes.
- Failure is a normal state: a starved engine flames out, it does not return an error.
- Quantities such as fuel never become negative.
- Randomness comes from a seeded generator that is passed in.
- Use public information only, and mark assumed values as assumptions.

## 7. Testing requirements

- Fuel drawn plus fuel remaining equals the starting amount.
- Spool-up and spool-down reach the target without overshoot at 120 Hz.
- A failed power bus disables exactly the systems on it.
- Radar detects a larger target at a longer range, and nothing outside its field of regard.

## 8. Common failure cases

| Symptom | Cause and fix |
| --- | --- |
| Thrust follows the throttle instantly | The spool lag is missing. |
| The engine runs on an empty tank | The supplied amount from `draw` was ignored. |
| Radar sees through the aircraft | The field of regard is not checked in the body frame. |
| A failure never recovers, or always does | State transitions are implicit. Use an explicit mode enum. |

## 9. Integration rules

- Thrust goes into the `ForceAccumulator`; systems never change `FlightState`.
- `combat` maps damage to a `SystemId`; this crate applies it to `SystemHealth`.
- `ui` and `audio` read snapshots and alerts only.

## 10. Quality checklist

- [ ] Every state has a defined exit.
- [ ] Each failure mode has a test.
- [ ] Quantities stay in range over a long run.
- [ ] Time constants and sources are documented.

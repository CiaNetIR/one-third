---
name: flight-dynamics-simulation
description: Implement rigid-body motion, integration, mass properties and coordinate frames. Use for changes to FlightState, ForceAccumulator, FlightModel or attitude code.
---

# Flight dynamics simulation

## 1. Skill name

`flight-dynamics-simulation`

## 2. Description

Implement rigid-body motion, integration, mass properties and coordinate frames. Use for changes to FlightState, ForceAccumulator, FlightModel or attitude code.

## 3. Scope

In scope:

- Six-degree-of-freedom equations of motion.
- Quaternion attitude and frame conversion.
- Mass, inertia, integration accuracy and stability.

Out of scope: aerodynamic coefficients (`aerodynamics-engineering`) and engine behaviour (`aircraft-systems-simulation`).

## 4. Required technical knowledge

- Newton-Euler equations in a rotating body frame.
- NED and forward-right-down conventions.
- Integrator order, stability and error growth.

## 5. Workflow

1. State the equation, frames and units in the documentation.
2. Derive a case with a known analytic answer.
3. Write that case as a test in `tests/flight_model_tests.rs`.
4. Implement the change and compare the error at 60, 120 and 240 Hz.
5. Record any change in accuracy or cost.

## 6. Engineering standards

- Loads are body-frame and act about the centre of mass.
- An offset force adds the moment `arm × force`.
- The flight model adds gravity; callers never do.
- Normalise the attitude after every step, through `attitude::normalize`.
- Use Euler angles for display and input only.
- A failed step leaves the state unchanged.

## 7. Testing requirements

- Free fall, balanced flight and constant rotation match analytic results.
- Quaternion length stays within 1e-12 of one over long runs.
- Zero, negative and infinite timesteps are rejected.
- Torque-free motion with unequal inertia conserves angular momentum within a stated tolerance.

## 8. Common failure cases

| Symptom | Cause and fix |
| --- | --- |
| The aircraft turns the wrong way | A sign or frame is wrong. Check against the axis table and the sign tests. |
| It gains energy on its own | The integrator or timestep is unstable. Compare energy at a smaller step. |
| Attitude drifts or shears | The quaternion was not normalised. |
| Spin behaviour looks wrong | The `ω × Iω` term is missing or has the wrong sign. |

## 9. Integration rules

- Aerodynamics, thrust and stores all add to one `ForceAccumulator` per step.
- Other crates read `FlightState`; only a `FlightModel` changes it.
- Update `MassProperties` after fuel burn or a store release.

## 10. Quality checklist

- [ ] Units and frames are documented.
- [ ] An analytic test covers the change.
- [ ] No Euler angles are used in integration.
- [ ] The result was compared at more than one timestep.

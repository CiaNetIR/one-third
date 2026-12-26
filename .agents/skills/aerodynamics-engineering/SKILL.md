---
name: aerodynamics-engineering
description: Model lift, drag, side force and aerodynamic moments across the flight envelope. Use when implementing AerodynamicsModel or adding coefficient data.
---

# Aerodynamics engineering

## 1. Skill name

`aerodynamics-engineering`

## 2. Description

Model lift, drag, side force and aerodynamic moments across the flight envelope. Use when implementing AerodynamicsModel or adding coefficient data.

## 3. Scope

In scope:

- Force and moment coefficients and their derivatives.
- Stall, post-stall, compressibility and control effectiveness.
- The standard atmosphere and wind effects.

Out of scope: integration of motion (`flight-dynamics-simulation`).

## 4. Required technical knowledge

- Lift, drag and moment coefficients, reference area, chord and span.
- Static and dynamic stability derivatives.
- Transonic drag rise, and wind-axis to body-axis transformation.

## 5. Workflow

1. Find a public, citable data source for the airframe or a similar one.
2. Record its reference dimensions, axes and sign conventions.
3. Convert the data to the project frames and store it as tables.
4. Implement `AerodynamicsModel::loads` as a pure function.
5. Check trim, stall speed and roll rate against reference values.

## 6. Engineering standards

- Cite the source and license of every data table.
- Interpolate continuously; loads must not jump between table cells.
- Define behaviour outside the table instead of extrapolating without limit.
- Non-dimensionalise rates by true airspeed, with a lower limit on speed.
- Loads tend to zero as dynamic pressure tends to zero.

## 7. Testing requirements

- Zero airspeed gives zero load and no NaN.
- A symmetric aircraft with no sideslip has no side force, roll or yaw.
- Pitch, roll and yaw damping oppose the motion.
- Lift rises with angle of attack before the stall and falls after it.
- Level trim exists at a documented speed and altitude.

## 8. Common failure cases

| Symptom | Cause and fix |
| --- | --- |
| The nose oscillates with growing amplitude | Pitch damping is missing, or the centre of mass is too far aft. |
| Forces explode near zero airspeed | Rates are divided by speed without a lower limit. |
| The aircraft accelerates by itself | Lift or drag was applied in the wrong axes. Check the rotation by angle of attack. |
| The stall feels like a switch | The table is too coarse. Add points around the critical angle. |

## 9. Integration rules

- Read only `AeroContext`; hold no hidden state.
- Return loads about the centre of mass, and convert from the reference point first.
- Report the critical angle of attack so that audio and HUD can warn the pilot.

## 10. Quality checklist

- [ ] Sources are cited and may be used.
- [ ] Signs are tested for all six components.
- [ ] The model is finite over the whole input range.
- [ ] Reference values are met, or the deviation is documented.

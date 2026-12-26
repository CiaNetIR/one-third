---
name: game-ui-ux-engineering
description: Design and build the HUD, multi-function displays, menus, input settings and accessibility options. Use for work in the ui crate or the web shell.
---

# Game UI and UX engineering

## 1. Skill name

`game-ui-ux-engineering`

## 2. Description

Design and build the HUD, multi-function displays, menus, input settings and accessibility options. Use for work in the ui crate or the web shell.

## 3. Scope

In scope:

- Telemetry, symbology and display pages.
- Screen flow, menus, settings and onboarding.
- Input remapping and accessibility.

Out of scope: the drawing backend (`real-time-rendering`) and sensor logic.

## 4. Required technical knowledge

- HUD conventions: pitch ladder, flight-path marker and tapes.
- Interaction states, focus order and readable type.
- WCAG contrast, colour-vision differences and reduced motion.

## 5. Workflow

1. State the decision that the pilot has to make.
2. Choose the fewest values that support it.
3. Add them to the display model with unit tests.
4. Draw them, then check at small and large sizes over bright and dark scenes.
5. Watch someone use it without help.

## 6. Engineering standards

- Convert units in `ui` only, and label them.
- Do not rely on colour alone.
- A warning says what is wrong, and is ordered by urgency.
- Illegal commands leave the screen unchanged and give a reason.
- Scale with the viewport and respect the reduced-motion setting.

## 7. Testing requirements

- Test unit conversions with known values.
- Test every allowed screen transition and a sample of refused ones.
- Test missing data: no contacts, no weapon, no fuel capacity.
- Check keyboard-only use of all menus.

## 8. Common failure cases

| Symptom | Cause and fix |
| --- | --- |
| Symbols do not match the outside view | The HUD uses another camera or field of view. Share the camera. |
| Digits flicker and cannot be read | They update every frame. Limit the update rate and add hysteresis. |
| The HUD vanishes against bright sky | Contrast is too low. Add an outline or adapt brightness. |
| Keys act in the menu and the aircraft | Input is not routed by screen. Check `simulation_running`. |

## 9. Integration rules

- Read snapshots; never change simulation state from the interface.
- Send intentions as `UiCommand` values.
- Agree new alerts with the owners of `aircraft-systems` and `audio`.

## 10. Quality checklist

- [ ] Values and units are correct.
- [ ] Text is readable at the smallest supported size.
- [ ] All actions work without a mouse, except where aiming needs one.
- [ ] Empty, loading and error states are designed.
- [ ] Contrast was measured.

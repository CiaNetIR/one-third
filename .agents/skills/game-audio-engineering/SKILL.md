---
name: game-audio-engineering
description: Implement engine, wind, weapon, cockpit and warning sounds with spatial playback in the browser. Use for work in the audio crate or its Web Audio backend.
---

# Game audio engineering

## 1. Skill name

`game-audio-engineering`

## 2. Description

Implement engine, wind, weapon, cockpit and warning sounds with spatial playback in the browser. Use for work in the audio crate or its Web Audio backend.

## 3. Scope

In scope:

- Implementations of `AudioEngine`.
- Distance, Doppler, occlusion and mixing.
- Engine and wind synthesis, and warning tones.

Out of scope: decisions about when an event occurs, which belong to the simulation.

## 4. Required technical knowledge

- The Web Audio graph, scheduling and autoplay rules.
- Decibels, loudness and dynamic range.
- Loop design, crossfading and granular or layered engine sound.

## 5. Workflow

1. List the event, its emitter, its bus and its priority.
2. Prepare the sound with a recorded license.
3. Trigger it through `SoundEvent` or the continuous parameters.
4. Listen in a full mix, on speakers and headphones.
5. Check voice count and CPU time in a busy scene.

## 6. Engineering standards

- Start audio only from a user gesture, through `unlock`.
- Ramp every gain change; never jump.
- Warnings remain audible above engines and weapons.
- Limit the voice count and drop the quietest first.
- Give every audible warning a visual equivalent.

## 7. Testing requirements

- Gain falls with distance and never exceeds one.
- Doppler stays within its limits for supersonic sources.
- Events before `unlock` return `NotUnlocked`.
- `NullAudioEngine` records the expected events in simulation tests.

## 8. Common failure cases

| Symptom | Cause and fix |
| --- | --- |
| There is no sound at all | The audio context is suspended. Call `unlock` from a click or key press. |
| Clicks when a sound starts or stops | The gain changes abruptly. Use a short ramp. |
| Pitch jumps as aircraft pass | Doppler uses unsmoothed positions. Use interpolated state. |
| The mix distorts in combat | Too many voices are summed. Add a limiter and priorities. |

## 9. Integration rules

- The game loop turns simulation events into `SoundEvent`s.
- Use the NED frame at the interface and convert inside the backend.
- Pause or fade audio when the page is hidden.

## 10. Quality checklist

- [ ] The sound has a recorded license.
- [ ] It sits on the right bus and responds to the volume setting.
- [ ] It starts and stops without clicks.
- [ ] It was heard in a full combat mix.

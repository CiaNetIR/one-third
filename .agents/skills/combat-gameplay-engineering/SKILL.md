---
name: combat-gameplay-engineering
description: Implement weapons, ballistics, guidance, target tracking and damage. Use for work in the combat crate.
---

# Combat gameplay engineering

## 1. Skill name

`combat-gameplay-engineering`

## 2. Description

Implement weapons, ballistics, guidance, target tracking and damage. Use for work in the combat crate.

## 3. Scope

In scope:

- Implementations of `Weapon`, `GuidanceLaw`, `TargetTracker` and `DamageModel`.
- Projectile motion and collision.
- Countermeasures, balance data and scoring events.

Out of scope: AI decisions (`game-ai-engineering`) and visual or audio effects.

## 4. Required technical knowledge

- Exterior ballistics and lead computation.
- Proportional navigation and seeker limits.
- Swept collision tests for fast objects.

## 5. Workflow

1. Write the rule in one paragraph, including how a player can counter it.
2. Put numbers in a data structure such as `WeaponSpec`, not in code.
3. Implement the rule and return events for its effects.
4. Test it in a headless engagement.
5. Playtest and record balance changes with their reason.

## 6. Engineering standards

- A refused shot consumes no ammunition and says why.
- Projectiles inherit the velocity of the aircraft.
- Collision tests sweep the whole step; a 1,000 m/s round moves 8 m per step.
- Weapons use `TargetTrack`, not the true state of the target.
- The same rules apply to the player and AI.

## 7. Testing requirements

- Lead computation meets a target with constant velocity.
- A guided missile hits a crossing target and misses one beyond its limits.
- Cooldown, empty and no-lock paths return the right error.
- Fast projectiles cannot pass through a target between steps.

## 8. Common failure cases

| Symptom | Cause and fix |
| --- | --- |
| Bullets pass through aircraft | Only end points are tested. Sweep the segment. |
| Missiles orbit the target | The gain is too low, or the acceleration limit is reached. Check the closing speed. |
| Rounds trail behind a fast aircraft | The shooter's velocity was not added. |
| One hit is counted many times | The projectile stays alive after impact. Remove it with the hit event. |

## 9. Integration rules

- Emit `LaunchEvent` and `DamageReport`; the game loop creates entities, sounds and effects.
- Take contacts from `aircraft-systems` and never query the world directly.
- Expose the reasons for refusal so that the HUD can show them.

## 10. Quality checklist

- [ ] The rule has a counter and a test.
- [ ] Values live in data.
- [ ] Friendly fire, simultaneous hits and destroyed shooters were considered.
- [ ] No presentation code is in the crate.

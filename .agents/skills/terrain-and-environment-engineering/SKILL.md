---
name: terrain-and-environment-engineering
description: Build streamed terrain, sky, clouds, weather and wind. Use for terrain tiles, height queries, atmosphere rendering or weather data.
---

# Terrain and environment engineering

## 1. Skill name

`terrain-and-environment-engineering`

## 2. Description

Build streamed terrain, sky, clouds, weather and wind. Use for terrain tiles, height queries, atmosphere rendering or weather data.

## 3. Scope

In scope:

- Height data, tiles, streaming and levels of detail.
- Terrain height and normal queries for simulation.
- Sun, sky, haze, clouds, wind and turbulence.

Out of scope: aircraft models and generic render passes.

## 4. Required technical knowledge

- Clipmaps or quadtree terrain and crack-free transitions.
- Atmospheric scattering and aerial perspective.
- Digital elevation data, its projections and licenses.

## 5. Workflow

1. Choose the area, resolution and data source, and record the license.
2. Convert the data into tiles with a documented projection to NED.
3. Implement the CPU height query first and test it.
4. Render the same data and compare it with the query.
5. Fly low and fast to test streaming.

## 6. Engineering standards

- Collision uses the CPU height query and never depends on what is drawn.
- Simulation results do not depend on which tiles have loaded; mission areas load before the start.
- Wind is a deterministic function of position, time and seed.
- Set a fixed memory limit for tiles and evict the least useful one.

## 7. Testing requirements

- Height queries match known sample points and are continuous across tile borders.
- Adjacent levels of detail share the same edge vertices.
- Eviction keeps memory below the limit during a long flight.
- Wind has the configured mean over a long sample.

## 8. Common failure cases

| Symptom | Cause and fix |
| --- | --- |
| Cracks between tiles | Edges differ in detail. Stitch them or add skirts. |
| The aircraft crashes above the visible ground | Render and collision data differ. Derive both from one source. |
| Hitches while flying low | Tiles are decoded in one frame. Spread the work and load ahead along the flight path. |
| Terrain shimmers | Positions are not camera-relative, or mip maps are missing. |

## 9. Integration rules

- Provide wind to `FlightState::air_data` as a NED vector in m/s.
- Draw through `FramePacket`; do not bypass the renderer.
- Share fog and sun parameters with all passes, so aircraft match the terrain.

## 10. Quality checklist

- [ ] The data license is recorded.
- [ ] Visual and collision heights agree within a stated tolerance.
- [ ] No cracks appear at any level of detail.
- [ ] Streaming was tested at maximum speed and low altitude.

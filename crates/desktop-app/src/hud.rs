//! Head-up display, cockpit displays, and symbols around targets.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use aircraft_systems::{FuelSystem, Powerplant, SystemsSnapshot};
use combat::{LockState, Weapon, WeaponKind};
use glam::{DVec3, Vec2, Vec3, vec2};
use renderer::world_to_render;
use simulation::{RadarWarning, STRUCTURE, Stage, terrain, warning};
use ui::HudTelemetry;

use crate::game::{Session, View, attitude, specific_force};
use crate::overlay::{AMBER, Align, BLUE, Canvas, Color, DIM, GREEN, RED, WHITE};
use crate::render::{Eye, PANEL_SIZE, airbase_position};

/// Symbols are larger on a small touch screen.
const TOUCH_ZOOM: f32 = 1.2;
/// Range of the radar scope in metres.
const SCOPE: f64 = 14_000.0;

/// Screen position of a direction from the camera, if it is in front.
fn project(eye: &Eye, size: Vec2, direction: Vec3) -> Option<Vec2> {
    let v = eye.rotation.inverse() * direction;
    if v.z > -0.02 {
        return None;
    }
    let f = size.y * 0.5 / (eye.fov * 0.5).tan();
    Some(size * 0.5 + vec2(v.x, -v.y) / -v.z * f)
}

fn telemetry(session: &Session) -> HudTelemetry {
    let player = session.world.player();
    let systems = SystemsSnapshot {
        fuel_remaining: player.fuel.remaining(),
        fuel_capacity: player.fuel.capacity(),
        ..SystemsSnapshot::default()
    };
    HudTelemetry::new(
        player.state(),
        &player.air,
        &systems,
        specific_force(player),
    )
}

/// Vertical tape with a boxed value.
struct Tape {
    x: f32,
    /// 1 when the scale is to the right of the box, -1 when to the left.
    side: f32,
    value: f32,
    /// Units per tick and ticks per label.
    step: f32,
    spacing: f32,
}

fn tape(canvas: &mut Canvas, tape: &Tape, middle: f32, s: f32) {
    let half = 190.0 * s;
    let x = tape.x;
    canvas.line(vec2(x, middle - half), vec2(x, middle + half), 1.6 * s, DIM);
    let first = (tape.value / tape.step).floor() as i32 - 9;
    for tick in first..first + 20 {
        let y = middle - (tick as f32 * tape.step - tape.value) / tape.step * tape.spacing * s;
        if (y - middle).abs() > half || tick < 0 {
            continue;
        }
        let major = tick % 5 == 0;
        let length = if major { 14.0 } else { 7.0 } * s * tape.side;
        canvas.line(vec2(x, y), vec2(x + length, y), 1.6 * s, DIM);
        if major && (y - middle).abs() > 22.0 * s {
            let align = if tape.side > 0.0 {
                Align::Left
            } else {
                Align::Right
            };
            let label = format!("{:.0}", tick as f32 * tape.step);
            let at = vec2(x + 21.0 * s * tape.side, y - 6.5 * s);
            canvas.text(at, 13.0 * s, align, DIM, &label);
        }
    }
    let (near, far) = (x + 8.0 * s * tape.side, x + 104.0 * s * tape.side);
    let points = [
        vec2(x, middle),
        vec2(near, middle - 17.0 * s),
        vec2(far, middle - 17.0 * s),
        vec2(far, middle + 17.0 * s),
        vec2(near, middle + 17.0 * s),
    ];
    canvas.fill(&points, [0.0, 0.04, 0.02, 0.5]);
    canvas.outline(&points, 2.0 * s, GREEN);
    let at = vec2((near + far) * 0.5, middle - 10.0 * s);
    canvas.text(
        at,
        20.0 * s,
        Align::Centre,
        GREEN,
        &format!("{:.0}", tape.value),
    );
}

fn compass(canvas: &mut Canvas, heading: f32, centre: Vec2, s: f32) {
    let half = 210.0 * s;
    let first = (heading / 5.0).floor() as i32 - 8;
    for tick in first..first + 18 {
        let x = centre.x + (tick as f32 * 5.0 - heading) * 5.6 * s;
        if (x - centre.x).abs() > half {
            continue;
        }
        let major = tick % 2 == 0;
        let length = if major { 11.0 } else { 6.0 } * s;
        canvas.line(vec2(x, centre.y), vec2(x, centre.y - length), 1.6 * s, DIM);
        if major && tick % 6 == 0 {
            let degrees = (tick * 5).rem_euclid(360);
            let label = match degrees {
                0 => "N".to_owned(),
                90 => "E".to_owned(),
                180 => "S".to_owned(),
                270 => "W".to_owned(),
                _ => format!("{:02}", degrees / 10),
            };
            let at = vec2(x, centre.y - 29.0 * s);
            canvas.text(at, 13.0 * s, Align::Centre, GREEN, &label);
        }
    }
    let low = centre + vec2(-34.0, 6.0) * s;
    let high = centre + vec2(34.0, 34.0) * s;
    canvas.bar(low, high, [0.0, 0.04, 0.02, 0.5]);
    canvas.frame(low, high, 1.8 * s, GREEN);
    let text = format!("{:03.0}", heading.rem_euclid(360.0) % 359.5);
    canvas.text(
        centre + vec2(0.0, 11.0) * s,
        18.0 * s,
        Align::Centre,
        GREEN,
        &text,
    );
}

/// Pitch ladder that overlays the real horizon.
fn ladder(canvas: &mut Canvas, eye: &Eye, size: Vec2, heading: f32, s: f32) {
    let direction = |bearing: f32, pitch: f32| {
        Vec3::new(
            bearing.sin() * pitch.cos(),
            pitch.sin(),
            -bearing.cos() * pitch.cos(),
        )
    };
    let centre = size * 0.5;
    for degrees in (-80_i32..=80).step_by(10) {
        let pitch = (degrees as f32).to_radians();
        let width = if degrees == 0 { 0.17 } else { 0.085 } / pitch.cos().max(0.25);
        let gap = 0.032 / pitch.cos().max(0.25);
        for side in [-1.0, 1.0] {
            let points =
                [gap, width].map(|a| project(eye, size, direction(heading + side * a, pitch)));
            let [Some(a), Some(b)] = points else { continue };
            if a.distance(centre) > size.y * 0.30 {
                continue;
            }
            if degrees < 0 {
                for part in 0..3 {
                    let at = |t: f32| a.lerp(b, (part as f32 + t) / 3.0);
                    canvas.line(at(0.1), at(0.75), 1.8 * s, GREEN);
                }
            } else {
                canvas.line(a, b, 1.8 * s, GREEN);
            }
            if degrees != 0 {
                let label = format!("{}", degrees.abs());
                let at = b + (b - a).normalize_or_zero() * 17.0 * s - vec2(0.0, 6.0 * s);
                canvas.text(at, 12.0 * s, Align::Centre, GREEN, &label);
            }
        }
    }
}

fn corners(canvas: &mut Canvas, at: Vec2, r: f32, width: f32, color: Color) {
    for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
        let corner = at + vec2(x, y) * r;
        canvas.line(corner, corner - vec2(x * r * 0.55, 0.0), width, color);
        canvas.line(corner, corner - vec2(0.0, y * r * 0.55), width, color);
    }
}

fn diamond(canvas: &mut Canvas, at: Vec2, r: f32, width: f32, color: Color) {
    let points = [vec2(0.0, -r), vec2(r, 0.0), vec2(0.0, r), vec2(-r, 0.0)].map(|p| at + p);
    canvas.outline(&points, width, color);
}

/// Boxes around bandits, the gun lead and incoming missiles.
fn symbols(canvas: &mut Canvas, session: &Session, eye: &Eye, size: Vec2, s: f32) {
    let world = &session.world;
    let player = world.player();
    let direction = |position: DVec3| (world_to_render(position) - eye.position).as_vec3();
    let inside = |p: &Vec2| p.cmpge(Vec2::ZERO).all() && p.cmple(size).all();
    for jet in world.jets().iter().skip(1).filter(|jet| jet.is_alive()) {
        let offset = direction(jet.state().position);
        let range = offset.length();
        let selected = player.target == Some(jet.id);
        let at = project(eye, size, offset).filter(inside);
        let Some(at) = at else {
            if selected {
                // Point to a target outside the view.
                let v = eye.rotation.inverse() * offset;
                let away = vec2(v.x, -v.y).normalize_or(Vec2::Y);
                let tip = size * 0.5 + away * 250.0 * s;
                let side = away.perp() * 11.0 * s;
                let base = tip - away * 24.0 * s;
                canvas.fill(&[tip, base + side, base - side], AMBER);
                let text = format!("{:.1} KM", range / 1_000.0);
                canvas.text(
                    base - away * 24.0 * s,
                    13.0 * s,
                    Align::Centre,
                    AMBER,
                    &text,
                );
            }
            continue;
        };
        if !selected {
            corners(canvas, at, 13.0 * s, 1.6 * s, [1.0, 0.45, 0.35, 0.8]);
            continue;
        }
        let (color, note) = match player.lock.state() {
            LockState::Locked => (RED, "SHOOT"),
            LockState::Acquiring(progress) => {
                let end = progress as f32 * TAU;
                canvas.arc(at, 33.0 * s, (0.0, end), 3.0 * s, AMBER);
                (AMBER, "LOCKING")
            }
            LockState::Searching => (GREEN, ""),
        };
        if player.lock.state() == LockState::Locked {
            diamond(canvas, at, 33.0 * s, 2.4 * s, RED);
        }
        corners(canvas, at, 21.0 * s, 2.4 * s, color);
        let text = format!("{:.1} KM", range / 1_000.0);
        canvas.text(
            at + vec2(0.0, 40.0 * s),
            14.0 * s,
            Align::Centre,
            color,
            &text,
        );
        canvas.text(
            at - vec2(0.0, 56.0 * s),
            14.0 * s,
            Align::Centre,
            color,
            note,
        );
        let health = (jet.structure / STRUCTURE) as f32;
        let left = at + vec2(-24.0, 60.0) * s;
        canvas.bar(left, left + vec2(48.0 * health, 3.0) * s, color);
    }
    if let Some(solution) = world.gun_solution() {
        let aim = world_to_render(solution.direction).as_vec3();
        if let Some(at) = project(eye, size, aim) {
            canvas.circle(at, 17.0 * s, 2.2 * s, AMBER);
            canvas.circle(at, 2.0 * s, 2.0 * s, AMBER);
        }
    }
    for (_, missile) in world.missiles() {
        if missile.target == Some(player.id) {
            if let Some(at) = project(eye, size, direction(missile.body.position)) {
                diamond(canvas, at, 13.0 * s, 2.4 * s, RED);
                canvas.text(
                    at + vec2(0.0, 19.0 * s),
                    12.0 * s,
                    Align::Centre,
                    RED,
                    "MISSILE",
                );
            }
        }
    }
    // Guide the way home.
    let home = airbase_position() + DVec3::Y * 20.0;
    let offset = (home - eye.position).as_vec3();
    if offset.length() > 2_600.0 {
        if let Some(at) = project(eye, size, offset).filter(inside) {
            canvas.line(at, at - vec2(0.0, 24.0 * s), 1.6 * s, BLUE);
            let text = format!("BASE {:.0} KM", offset.length() / 1_000.0);
            canvas.text(
                at - vec2(0.0, 42.0 * s),
                12.0 * s,
                Align::Centre,
                BLUE,
                &text,
            );
        }
    }
}

/// Radar scope with the own heading up.
fn scope(canvas: &mut Canvas, session: &Session, centre: Vec2, r: f32, s: f32) {
    let world = &session.world;
    let player = world.player();
    let own = player.state().position;
    let heading = attitude(player).0;
    canvas.fill(
        &(0..32)
            .map(|i| centre + Vec2::from_angle(i as f32 / 32.0 * TAU) * r)
            .collect::<Vec<_>>(),
        [0.0, 0.05, 0.03, 0.55],
    );
    for k in 1..=3 {
        let color = if k == 3 { GREEN } else { DIM };
        canvas.circle(centre, r * k as f32 / 3.0, 1.4 * s, color);
    }
    for side in [-1.0_f32, 1.0] {
        let edge = vec2((side * 1.05).sin(), -(1.05_f32).cos()) * r;
        canvas.line(centre, centre + edge, 1.2 * s, DIM);
    }
    let sweep = ((session.time() * 1.6).sin() * 1.05) as f32;
    let tip = centre + vec2(sweep.sin(), -sweep.cos()) * r;
    canvas.line(centre, tip, 2.0 * s, [0.36, 1.0, 0.52, 0.3]);
    let place = |position: DVec3| {
        let offset = position - own;
        let (sin, cos) = heading.sin_cos();
        let ahead = offset.x * cos + offset.y * sin;
        let right = offset.y * cos - offset.x * sin;
        let p = vec2(right as f32, -ahead as f32) / SCOPE as f32;
        (centre + p.clamp_length_max(1.0) * r, p.length() <= 1.0)
    };
    let base = DVec3::new(terrain::airbase::NORTH, terrain::airbase::EAST, 0.0);
    let (at, near) = place(base);
    if near {
        canvas.frame(
            at - Vec2::splat(4.0 * s),
            at + Vec2::splat(4.0 * s),
            1.6 * s,
            BLUE,
        );
    }
    for jet in world.jets().iter().skip(1).filter(|jet| jet.is_alive()) {
        let (at, _) = place(jet.state().position);
        let color = if player.target == Some(jet.id) {
            AMBER
        } else {
            RED
        };
        canvas.bar(at - Vec2::splat(3.5 * s), at + Vec2::splat(3.5 * s), color);
    }
    for (_, missile) in world.missiles() {
        let (at, _) = place(missile.body.position);
        let hostile = missile.target == Some(player.id);
        canvas.circle(at, 2.0 * s, 2.0 * s, if hostile { RED } else { WHITE });
    }
    let nose = [vec2(0.0, -8.0), vec2(6.0, 7.0), vec2(-6.0, 7.0)].map(|p| centre + p * s);
    canvas.fill(&nose, GREEN);
    if let RadarWarning::Missile { direction, .. } = world.radar_warning() {
        let body = player.state().attitude.conjugate() * direction;
        let angle = body.y.atan2(body.x) as f32;
        canvas.arc(
            centre,
            r + 9.0 * s,
            (angle - 0.3, angle + 0.3),
            6.0 * s,
            RED,
        );
    }
}

/// Weapon name and count.
fn stores(session: &Session) -> (&'static str, u32) {
    let player = session.world.player();
    match player.selected {
        WeaponKind::RadarMissile => ("RADAR AAM", player.radar),
        _ => ("INFRARED AAM", player.infrared),
    }
}

/// Status line and hint for the current part of the mission.
fn hint(session: &Session) -> Option<(&'static str, Color)> {
    let player = session.world.player();
    let bits = session.world.warnings();
    let blink = session.time() % 0.5 < 0.32;
    if matches!(session.world.radar_warning(), RadarWarning::Missile { .. }) {
        return blink.then_some(("MISSILE - BREAK AND FLARE [X]", RED));
    }
    for (bit, text) in [
        (warning::PULL_UP, "PULL UP"),
        (warning::STALL, "STALL - LOWER THE NOSE"),
        (warning::GEAR, "GEAR UP - CHECK [G]"),
        (warning::BOUNDARY, "LEAVING THE COMBAT AREA"),
        (warning::LOW_FUEL, "LOW FUEL"),
    ] {
        if bits & bit != 0 {
            return blink.then_some((text, if bit == warning::LOW_FUEL { AMBER } else { RED }));
        }
    }
    if session.world.stage() == Stage::Scramble {
        let speed = player.air.true_airspeed;
        return Some(if !player.on_ground() {
            if session.gear_down {
                ("GEAR UP [G]   FLAPS UP [F]", GREEN)
            } else {
                ("CLIMB TO MEET THE BANDITS", GREEN)
            }
        } else if player.controls.throttle < 0.7 && speed < 70.0 {
            ("HOLD [SHIFT] FOR FULL AFTERBURNER", GREEN)
        } else if speed > 78.0 {
            ("ROTATE - PULL UP [S]", AMBER)
        } else {
            ("ACCELERATE - KEEP STRAIGHT [Q] [E]", GREEN)
        });
    }
    None
}

/// The same hint without the names of keys.
fn without_keys(text: &'static str) -> &'static str {
    match text {
        "MISSILE - BREAK AND FLARE [X]" => "MISSILE - BREAK AND USE FLARES",
        "GEAR UP - CHECK [G]" => "CHECK GEAR",
        "GEAR UP [G]   FLAPS UP [F]" => "RAISE GEAR AND FLAPS",
        "HOLD [SHIFT] FOR FULL AFTERBURNER" => "PUSH THE THROTTLE TO THE TOP",
        "ROTATE - PULL UP [S]" => "ROTATE - PULL THE STICK DOWN",
        "ACCELERATE - KEEP STRAIGHT [Q] [E]" => "ACCELERATE - KEEP STRAIGHT",
        other => other,
    }
}

/// Draws the whole head-up display.
pub(crate) fn draw(canvas: &mut Canvas, session: &Session, size: (u32, u32)) {
    canvas.shadow = 0.42;
    let mut s = size.1 as f32 / 1_080.0;
    if session.touch.is_some() {
        // Squarer tablets are limited by their width.
        s = s.min(size.0 as f32 / 1_760.0) * TOUCH_ZOOM;
    }
    let size = vec2(size.0 as f32, size.1 as f32);
    let eye = session.eye();
    let world = &session.world;
    let player = world.player();
    if !player.is_alive() {
        messages(canvas, session, size, s);
        return;
    }
    let t = telemetry(session);
    let centre = size * 0.5;
    // Thumbs need the lower corners, so the tapes move in.
    let most = if session.touch.is_some() {
        360.0
    } else {
        520.0
    };
    let reach = (size.x * 0.27).min(most * s);
    let speed = Tape {
        x: centre.x - reach,
        side: -1.0,
        value: t.airspeed_knots as f32,
        step: 10.0,
        spacing: 19.0,
    };
    let altitude = Tape {
        x: centre.x + reach,
        side: 1.0,
        value: t.altitude_feet as f32,
        step: 100.0,
        spacing: 19.0,
    };
    tape(canvas, &speed, centre.y, s);
    tape(canvas, &altitude, centre.y, s);
    let small = 14.0 * s;
    // On a touch screen the thumbs cover what is below the tapes.
    let row = if session.touch.is_some() {
        -276.0
    } else {
        214.0
    } * s;
    let left = vec2(speed.x - 8.0 * s, centre.y + row);
    let lines = [
        format!("M {:.2}", t.mach),
        format!("G {:.1}", t.load_factor),
        format!("AOA {:.0}", t.angle_of_attack_degrees),
    ];
    for (row, line) in lines.iter().enumerate() {
        let at = left + vec2(0.0, row as f32 * 23.0 * s);
        canvas.text(at, small, Align::Right, GREEN, line);
    }
    let right = vec2(altitude.x + 8.0 * s, left.y);
    let lines = [
        format!("VS {:+.0}", t.vertical_speed_fpm / 100.0),
        format!("RALT {:.0}", player.height() * 3.281),
    ];
    for (row, line) in lines.iter().enumerate() {
        let at = right + vec2(0.0, row as f32 * 23.0 * s);
        canvas.text(at, small, Align::Left, GREEN, line);
    }
    compass(
        canvas,
        t.heading_degrees as f32,
        vec2(centre.x, 62.0 * s),
        s,
    );

    let forward = world_to_render(player.state().forward()).as_vec3();
    if matches!(session.view, View::Cockpit) {
        let heading = (t.heading_degrees as f32).to_radians();
        ladder(canvas, &eye, size, heading, s);
    }
    if matches!(session.view, View::Cockpit | View::Chase) {
        // Gun cross and flight path.
        let from = world_to_render(player.state().position) - eye.position;
        let far = |d: Vec3| from.as_vec3() + d * 1_500.0;
        if let Some(at) = project(&eye, size, far(forward)) {
            let r = 9.0 * s;
            canvas.line(at - vec2(r, 0.0), at + vec2(r, 0.0), 2.0 * s, GREEN);
            canvas.line(at - vec2(0.0, r), at + vec2(0.0, r), 2.0 * s, GREEN);
        }
        let velocity = world_to_render(player.state().velocity).as_vec3();
        if velocity.length() > 30.0 {
            if let Some(at) = project(&eye, size, far(velocity.normalize())) {
                canvas.circle(at, 8.0 * s, 2.0 * s, GREEN);
                for (a, b) in [
                    (vec2(8.0, 0.0), vec2(21.0, 0.0)),
                    (vec2(-8.0, 0.0), vec2(-21.0, 0.0)),
                    (vec2(0.0, -8.0), vec2(0.0, -17.0)),
                ] {
                    canvas.line(at + a * s, at + b * s, 2.0 * s, GREEN);
                }
            }
        }
    }
    symbols(canvas, session, &eye, size, s);
    let radius = 104.0 * s;
    let place = session.touch.map_or(
        vec2(36.0 * s + radius, size.y - 36.0 * s - radius),
        |margins| {
            vec2(
                margins.left * size.y + 36.0 * s + radius,
                100.0 * s + radius,
            )
        },
    );
    scope(canvas, session, place, radius, s);
    status(canvas, session, size, s);
    if session.hit_marker > 0.0 {
        for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            let d = vec2(x, y);
            canvas.line(centre + d * 13.0 * s, centre + d * 27.0 * s, 3.0 * s, WHITE);
        }
    }
    messages(canvas, session, size, s);
}

/// Engine, weapons and configuration at the lower right.
fn status(canvas: &mut Canvas, session: &Session, size: Vec2, s: f32) {
    let player = session.world.player();
    let t = telemetry(session);
    let high = session
        .touch
        .map_or(size - Vec2::splat(36.0 * s), |margins| {
            vec2(size.x - margins.right * size.y - 36.0 * s, 316.0 * s)
        });
    let low = high - vec2(294.0, 178.0) * s;
    canvas.bar(low, high, [0.0, 0.05, 0.03, 0.5]);
    canvas.frame(low, high, 1.4 * s, DIM);
    let (weapon, count) = stores(session);
    let mut row = low + vec2(14.0, 14.0) * s;
    let edge = high.x - 14.0 * s;
    let mut line = |label: &str, value: String, color: Color| {
        canvas.text(row, 14.0 * s, Align::Left, DIM, label);
        canvas.text(vec2(edge, row.y), 14.0 * s, Align::Right, color, &value);
        row.y += 23.0 * s;
    };
    let low_count = |n: u32| if n == 0 { RED } else { GREEN };
    line(weapon, count.to_string(), low_count(count));
    let rounds = player.gun.remaining();
    line("GUN", rounds.to_string(), low_count(rounds));
    line(
        "FLARES",
        player.flares.to_string(),
        low_count(player.flares),
    );
    let reheat = player.engine.reheat();
    let spool = player.engine.state().spool * 100.0;
    line(
        if reheat > 0.05 {
            "ENGINE - REHEAT"
        } else {
            "ENGINE"
        },
        format!("{:.0}%", spool + reheat * 10.0),
        if reheat > 0.05 { AMBER } else { GREEN },
    );
    line(
        "FUEL",
        format!("{:.0}%", t.fuel_fraction * 100.0),
        if t.fuel_fraction < 0.15 { RED } else { GREEN },
    );
    let mut flags = Vec::new();
    if player.gear.extension() > 0.02 {
        flags.push(if player.gear.is_down() {
            "GEAR"
        } else {
            "GEAR..."
        });
    }
    if session.flaps_down {
        flags.push("FLAPS");
    }
    if player.controls.airbrake > 0.1 {
        flags.push("AIRBRAKE");
    }
    if player.controls.brakes > 0.1 {
        flags.push("BRAKES");
    }
    line(
        "HULL",
        format!("{:.0}%", player.structure / STRUCTURE * 100.0),
        if player.structure < 40.0 { RED } else { GREEN },
    );
    let below = session.touch.map(|_| high.y + 12.0 * s);
    let at = vec2(high.x, below.unwrap_or(low.y - 24.0 * s));
    canvas.text(at, 14.0 * s, Align::Right, AMBER, &flags.join("  "));
}

fn messages(canvas: &mut Canvas, session: &Session, size: Vec2, s: f32) {
    let world = &session.world;
    let margins = session.touch.unwrap_or_default();
    let top = vec2(margins.left * size.y + 36.0 * s, 34.0 * s);
    canvas.text(
        top,
        17.0 * s,
        Align::Left,
        WHITE,
        &format!("SCORE {}", world.score()),
    );
    let text = format!(
        "WAVE {}   KILLS {}   BANDITS {}",
        world.wave(),
        world.kills(),
        world.bandits_left()
    );
    canvas.text(top + vec2(0.0, 29.0 * s), 13.0 * s, Align::Left, DIM, &text);
    let mut y = 150.0 * s;
    for message in &session.messages {
        let mut color = message.color;
        color[3] *= message.left.min(1.0);
        canvas.text(
            vec2(size.x * 0.5, y),
            21.0 * s,
            Align::Centre,
            color,
            &message.text,
        );
        y += 34.0 * s;
    }
    if let Some((text, color)) = hint(session) {
        let share = if session.touch.is_some() { 0.67 } else { 0.75 };
        let at = vec2(size.x * 0.5, size.y * share);
        let text = if session.touch.is_some() {
            without_keys(text)
        } else {
            text
        };
        canvas.text(at, 21.0 * s, Align::Centre, color, text);
    }
}

/// Contents of the three cockpit displays, side by side.
pub(crate) fn panels(session: &Session) -> Canvas {
    let mut canvas = Canvas::new();
    let page = PANEL_SIZE.1 as f32;
    let player = session.world.player();
    let t = telemetry(session);
    let title = |canvas: &mut Canvas, index: f32, text: &str| {
        let low = vec2(index * page, 0.0);
        canvas.bar(low, low + Vec2::splat(page), [0.005, 0.018, 0.022, 1.0]);
        canvas.text(
            low + vec2(page * 0.5, 22.0),
            22.0,
            Align::Centre,
            BLUE,
            text,
        );
    };

    title(&mut canvas, 0.0, "RADAR");
    scope(&mut canvas, session, vec2(page * 0.5, 285.0), 195.0, 1.7);

    title(&mut canvas, 1.0, "ATTITUDE");
    let (_, pitch, roll) = attitude(player);
    horizon(
        &mut canvas,
        vec2(page * 1.5, 240.0),
        165.0,
        pitch as f32,
        roll as f32,
    );
    let row = [
        format!("{:.0} KT", t.airspeed_knots),
        format!("{:03.0}", t.heading_degrees),
        format!("{:.0} FT", t.altitude_feet),
    ];
    for (i, text) in row.iter().enumerate() {
        let x = page * (1.18 + 0.32 * i as f32);
        canvas.text(vec2(x, 446.0), 23.0, Align::Centre, GREEN, text);
    }

    title(&mut canvas, 2.0, "ENGINE / STORES");
    let x = page * 2.0;
    let spool = player.engine.state().spool as f32;
    let reheat = player.engine.reheat() as f32;
    for (i, (label, value, color)) in [
        ("RPM", spool, GREEN),
        ("A/B", reheat, AMBER),
        ("FUEL", t.fuel_fraction as f32, BLUE),
    ]
    .into_iter()
    .enumerate()
    {
        let centre = vec2(x + 95.0 + 160.0 * i as f32, 145.0);
        canvas.arc(centre, 56.0, (-2.4, 2.4), 3.0, DIM);
        canvas.arc(
            centre,
            56.0,
            (-2.4, -2.4 + 4.8 * value.clamp(0.0, 1.0)),
            9.0,
            color,
        );
        let percent = format!("{:.0}", value * 100.0);
        canvas.text(
            centre - vec2(0.0, 12.0),
            24.0,
            Align::Centre,
            WHITE,
            &percent,
        );
        canvas.text(centre + vec2(0.0, 52.0), 17.0, Align::Centre, color, label);
    }
    let (weapon, _) = stores(session);
    for (row, (label, count)) in [
        ("INFRARED AAM", player.infrared),
        ("RADAR AAM", player.radar),
        ("GUN 20MM", player.gun.remaining()),
        ("FLARES", player.flares),
    ]
    .into_iter()
    .enumerate()
    {
        let y = 262.0 + 52.0 * row as f32;
        let active = label == weapon;
        if active {
            canvas.frame(
                vec2(x + 34.0, y - 12.0),
                vec2(x + 478.0, y + 34.0),
                2.5,
                AMBER,
            );
        }
        let color = if active { AMBER } else { GREEN };
        canvas.text(vec2(x + 48.0, y), 22.0, Align::Left, color, label);
        let value = count.to_string();
        canvas.text(vec2(x + 464.0, y), 22.0, Align::Right, color, &value);
    }
    canvas
}

/// Artificial horizon in a circle.
fn horizon(canvas: &mut Canvas, centre: Vec2, r: f32, pitch: f32, roll: f32) {
    // Angle of the chord where ground meets sky.
    let drop = (pitch / 0.7).clamp(-0.98, 0.98);
    let half = drop.acos();
    let circle = |a: f32| centre + Vec2::from_angle(a - roll) * r;
    let part = |from: f32, to: f32| -> Vec<Vec2> {
        (0..=24)
            .map(|i| circle(from + (to - from) * i as f32 / 24.0))
            .collect()
    };
    let down = FRAC_PI_2;
    canvas.fill(&part(down - half, down + half), [0.30, 0.17, 0.07, 1.0]);
    canvas.fill(
        &part(down + half, down - half + TAU),
        [0.08, 0.27, 0.55, 1.0],
    );
    canvas.line(circle(down - half), circle(down + half), 3.0, WHITE);
    let axis = Vec2::from_angle(-roll);
    let up = -axis.perp();
    for degrees in [-30_i16, -20, -10, 10, 20, 30] {
        let offset = (f32::from(degrees).to_radians() - pitch) / 0.7 * r;
        if offset.abs() < r * 0.8 {
            let at = centre + up * offset;
            let w = 28.0;
            canvas.line(at - axis * w, at + axis * w, 2.0, WHITE);
        }
    }
    canvas.circle(centre, r, 3.0, DIM);
    for side in [-1.0, 1.0] {
        let at = centre + vec2(side * 40.0, 0.0);
        canvas.line(at, at + vec2(side * 42.0, 0.0), 5.0, AMBER);
    }
    canvas.circle(centre, 4.0, 4.0, AMBER);
    let pointer = centre + Vec2::from_angle(-FRAC_PI_2 - roll) * (r - 14.0);
    canvas.circle(pointer, 3.0, 4.0, WHITE);
    debug_assert!(half <= PI);
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Quat;

    #[test]
    fn projection_agrees_with_the_picture() {
        let eye = Eye {
            position: DVec3::ZERO,
            rotation: Quat::IDENTITY,
            fov: FRAC_PI_2,
        };
        let size = vec2(200.0, 100.0);
        let at = |v| project(&eye, size, v);
        assert_eq!(at(Vec3::NEG_Z), Some(vec2(100.0, 50.0)));
        let corner = at(Vec3::new(2.0, 1.0, -1.0)).expect("it is in front");
        assert!(corner.distance(vec2(200.0, 0.0)) < 1e-3);
        assert_eq!(at(Vec3::Z), None);
    }
}

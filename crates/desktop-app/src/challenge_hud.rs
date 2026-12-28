//! Overlay of the challenge modes: checkpoint rings, targets and status.

use glam::{DVec3, Vec2, vec2};
use renderer::world_to_render;

use crate::challenge::{
    AIM_ALONG, COURSE_NAMES, RING_RADIUS, RUNWAY_HALF_WIDTH, TARGET_NAMES, TARGET_RADIUS,
    THRESHOLD_ALONG, ZONE_END, ZONE_START, approach_deviation, clock, course_record,
    glide_slope_height, landing_rating, par_time, star_text,
};
use crate::game::Session;
use crate::mission::Mode;
use crate::overlay::{AMBER, Align, BLUE, Canvas, Color, GREEN, WHITE};
use crate::render::Eye;

const RING: Color = [0.25, 0.95, 1.0, 0.95];
const RING_NEXT: Color = [1.0, 0.78, 0.2, 1.0];

/// Projects a world point (NED) to pixels, or nothing behind the camera.
fn project(eye: &Eye, point: DVec3, size: (u32, u32)) -> Option<(Vec2, f32)> {
    let relative = (world_to_render(point) - eye.position).as_vec3();
    let camera = eye.rotation.inverse() * relative;
    let depth = -camera.z;
    if depth < 1.0 {
        return None;
    }
    let aspect = size.0 as f32 / size.1 as f32;
    let f = 1.0 / (eye.fov * 0.5).tan();
    let x = (camera.x / depth) * f / aspect;
    let y = (camera.y / depth) * f;
    let pixel = vec2(
        (x + 1.0) * 0.5 * size.0 as f32,
        (1.0 - y) * 0.5 * size.1 as f32,
    );
    Some((pixel, depth))
}

/// A point in camera space: `x` right, `y` up, `depth` ahead of the camera.
#[derive(Debug, Clone, Copy)]
struct Cam {
    x: f32,
    y: f32,
    depth: f32,
}

const NEAR: f32 = 1.0;

fn to_camera(eye: &Eye, point: DVec3) -> Cam {
    let relative = (world_to_render(point) - eye.position).as_vec3();
    let camera = eye.rotation.inverse() * relative;
    Cam {
        x: camera.x,
        y: camera.y,
        depth: -camera.z,
    }
}

fn to_pixel(eye: &Eye, cam: Cam, size: (u32, u32)) -> Vec2 {
    let depth = cam.depth.max(NEAR);
    let aspect = size.0 as f32 / size.1 as f32;
    let f = 1.0 / (eye.fov * 0.5).tan();
    let x = (cam.x / depth) * f / aspect;
    let y = (cam.y / depth) * f;
    vec2(
        (x + 1.0) * 0.5 * size.0 as f32,
        (1.0 - y) * 0.5 * size.1 as f32,
    )
}

/// Points of a ring in camera space.
fn ring_points(eye: &Eye, centre: DVec3, normal: DVec3, radius: f64, count: usize) -> Vec<Cam> {
    let n = normal.normalize_or(DVec3::X);
    let side = n.cross(DVec3::Z).normalize_or(DVec3::Y);
    let up = side.cross(n).normalize_or(DVec3::NEG_Z);
    (0..=count)
        .map(|k| {
            let a = std::f64::consts::TAU * k as f64 / count as f64;
            to_camera(eye, centre + (side * a.cos() + up * a.sin()) * radius)
        })
        .collect()
}

/// Clips a segment against the near plane; nothing if it is all behind.
fn clip_near(a: Cam, b: Cam) -> Option<(Cam, Cam)> {
    let (a_in, b_in) = (a.depth >= NEAR, b.depth >= NEAR);
    if !a_in && !b_in {
        return None;
    }
    if a_in && b_in {
        return Some((a, b));
    }
    let t = (NEAR - a.depth) / (b.depth - a.depth);
    let m = Cam {
        x: a.x + (b.x - a.x) * t,
        y: a.y + (b.y - a.y) * t,
        depth: NEAR,
    };
    Some(if a_in { (a, m) } else { (m, b) })
}

/// Draws a closed polyline, keeping the parts in front of the camera, so a
/// ring stays visible when the aircraft flies through or beside it.
fn polyline(
    canvas: &mut Canvas,
    eye: &Eye,
    points: &[Cam],
    size: (u32, u32),
    width: f32,
    color: Color,
) {
    for pair in points.windows(2) {
        if let Some((a, b)) = clip_near(pair[0], pair[1]) {
            canvas.line(to_pixel(eye, a, size), to_pixel(eye, b, size), width, color);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn ring(
    canvas: &mut Canvas,
    eye: &Eye,
    centre: DVec3,
    normal: DVec3,
    radius: f64,
    size: (u32, u32),
    color: Color,
    width: f32,
) {
    let points = ring_points(eye, centre, normal, radius, 48);
    polyline(canvas, eye, &points, size, width, color);
}

/// Chevron on the far side of the next ring that shows the way through it.
fn direction_cue(
    canvas: &mut Canvas,
    eye: &Eye,
    centre: DVec3,
    normal: DVec3,
    size: (u32, u32),
    scale: f32,
) {
    let n = normal.normalize_or(DVec3::X);
    let side = n.cross(DVec3::Z).normalize_or(DVec3::Y);
    let tip = centre + n * 260.0;
    let left = centre + n * 120.0 + side * 70.0;
    let right = centre + n * 120.0 - side * 70.0;
    let pts = [left, tip, right].map(|p| to_camera(eye, p));
    polyline(canvas, eye, &pts, size, 5.0 * scale, RING_NEXT);
}

/// Arrow at the edge of the screen pointing to the next ring when it is off
/// screen or behind the camera.
fn off_screen_arrow(canvas: &mut Canvas, eye: &Eye, target: DVec3, size: (u32, u32), scale: f32) {
    let cam = to_camera(eye, target);
    let (w, h) = (size.0 as f32, size.1 as f32);
    let centre = vec2(w * 0.5, h * 0.5);
    let mut dir = if cam.depth >= NEAR {
        let p = to_pixel(eye, cam, size);
        let margin = 60.0 * scale;
        let inside = p.x > margin && p.x < w - margin && p.y > margin && p.y < h - margin;
        if inside {
            return;
        }
        p - centre
    } else {
        // Behind: point to the side the ring is on, or down if straight behind.
        let d = vec2(cam.x, -cam.y);
        if d.length() < 1e-3 { vec2(0.0, 1.0) } else { d }
    };
    if dir.length() < 1e-3 {
        dir = vec2(0.0, -1.0);
    }
    dir = dir.normalize();
    // Where the ray from the centre leaves the inner screen area.
    let half = vec2(w * 0.5 - 90.0 * scale, h * 0.5 - 90.0 * scale);
    let tx = if dir.x.abs() > 1e-6 {
        half.x / dir.x.abs()
    } else {
        f32::INFINITY
    };
    let ty = if dir.y.abs() > 1e-6 {
        half.y / dir.y.abs()
    } else {
        f32::INFINITY
    };
    let at = centre + dir * tx.min(ty);
    let side = vec2(-dir.y, dir.x);
    let arrow = [
        at + dir * 34.0 * scale,
        at - dir * 18.0 * scale + side * 24.0 * scale,
        at - dir * 6.0 * scale,
        at - dir * 18.0 * scale - side * 24.0 * scale,
    ];
    canvas.fill(&arrow, RING_NEXT);
    canvas.outline(&arrow, 2.0 * scale, [0.0, 0.02, 0.05, 0.8]);
}

/// World point in the runway frame, `up` metres above the runway.
fn runway_point(airport: &simulation::iran::Airport, along: f64, across: f64, up: f64) -> DVec3 {
    let (north, east) = airport.world(along, across);
    DVec3::new(north, east, -(airport.elevation() + up))
}

/// Draws a world segment, clipped at the near plane.
fn segment(
    canvas: &mut Canvas,
    eye: &Eye,
    a: DVec3,
    b: DVec3,
    size: (u32, u32),
    width: f32,
    color: Color,
) {
    if let Some((a, b)) = clip_near(to_camera(eye, a), to_camera(eye, b)) {
        canvas.line(to_pixel(eye, a, size), to_pixel(eye, b, size), width, color);
    }
}

/// Glide-slope corridor: two lines on the 3° slope from 9 km out to the aiming
/// point, gates across them, the touchdown zone and the centre line.
fn glide_slope(
    canvas: &mut Canvas,
    eye: &Eye,
    airport: &simulation::iran::Airport,
    size: (u32, u32),
    scale: f32,
) {
    let half = RUNWAY_HALF_WIDTH;
    let start = AIM_ALONG - 9_000.0;
    let steps = 36;
    for side in [-half, half] {
        let pts: Vec<Cam> = (0..=steps)
            .map(|k| {
                let along = start + (AIM_ALONG - start) * f64::from(k) / f64::from(steps);
                to_camera(
                    eye,
                    runway_point(airport, along, side, glide_slope_height(along)),
                )
            })
            .collect();
        polyline(
            canvas,
            eye,
            &pts,
            size,
            3.0 * scale,
            [0.36, 1.0, 0.52, 0.85],
        );
    }
    // Gates every 1 500 m along the slope.
    let mut along = start;
    while along < AIM_ALONG - 200.0 {
        let up = glide_slope_height(along);
        segment(
            canvas,
            eye,
            runway_point(airport, along, -half * 1.6, up),
            runway_point(airport, along, half * 1.6, up),
            size,
            2.5 * scale,
            [0.36, 1.0, 0.52, 0.55],
        );
        along += 1_500.0;
    }
    // Centre line on the ground.
    segment(
        canvas,
        eye,
        runway_point(airport, THRESHOLD_ALONG, 0.0, 1.0),
        runway_point(airport, -THRESHOLD_ALONG, 0.0, 1.0),
        size,
        2.0 * scale,
        [0.95, 0.97, 1.0, 0.6],
    );
    // Touchdown zone box.
    let zone = [
        (ZONE_START, -half),
        (ZONE_END, -half),
        (ZONE_END, half),
        (ZONE_START, half),
        (ZONE_START, -half),
    ]
    .map(|(a, c)| to_camera(eye, runway_point(airport, a, c, 1.0)));
    polyline(canvas, eye, &zone, size, 4.0 * scale, RING_NEXT);
}

/// Deviation indicator: a vertical scale for the glide slope and a horizontal
/// one for the centre line, with a dot for the aircraft.
#[allow(clippy::too_many_arguments)]
fn deviation_indicator(
    canvas: &mut Canvas,
    vertical: f64,
    across: f64,
    size: (u32, u32),
    scale: f32,
) {
    let (w, h) = (size.0 as f32, size.1 as f32);
    let centre = vec2(w * 0.5, h * 0.74);
    let arm = 120.0 * scale;
    let faint = [0.95, 0.97, 1.0, 0.55];
    canvas.line(
        centre - vec2(arm, 0.0),
        centre + vec2(arm, 0.0),
        2.0 * scale,
        faint,
    );
    canvas.line(
        centre - vec2(0.0, arm),
        centre + vec2(0.0, arm),
        2.0 * scale,
        faint,
    );
    for k in [-1.0f32, -0.5, 0.5, 1.0] {
        let t = k * arm;
        canvas.line(
            centre + vec2(t, -6.0 * scale),
            centre + vec2(t, 6.0 * scale),
            2.0 * scale,
            faint,
        );
        canvas.line(
            centre + vec2(-6.0 * scale, t),
            centre + vec2(6.0 * scale, t),
            2.0 * scale,
            faint,
        );
    }
    // Full deflection: 60 m vertically, 40 m laterally.
    let vy = (vertical / 60.0).clamp(-1.0, 1.0) as f32 * arm;
    let vx = (across / 40.0).clamp(-1.0, 1.0) as f32 * arm;
    // Too high: the slope bar is below the aircraft, so draw it below centre.
    let slope_color = if vertical.abs() < 15.0 { GREEN } else { AMBER };
    let line_color = if across.abs() < 8.0 { GREEN } else { AMBER };
    canvas.line(
        centre + vec2(-arm, vy),
        centre + vec2(arm, vy),
        4.0 * scale,
        slope_color,
    );
    canvas.line(
        centre + vec2(vx, -arm),
        centre + vec2(vx, arm),
        4.0 * scale,
        line_color,
    );
    canvas.circle(centre, 5.0 * scale, 2.5 * scale, WHITE);
    let _ = size;
}

/// Draws the challenge overlay.
pub(crate) fn draw(canvas: &mut Canvas, session: &Session, size: (u32, u32)) {
    let Some(challenge) = &session.challenge else {
        return;
    };
    let eye = session.eye();
    let scale = size.1 as f32 / 1_080.0;
    let safe_top = session.touch.map_or(0.0, |m| m.top * size.1 as f32);
    let player = session.world.player();
    let position = player.state().position;
    match challenge.mode {
        Mode::Race => {
            for (index, centre) in challenge
                .rings
                .iter()
                .enumerate()
                .skip(challenge.next)
                .take(3)
            {
                let next = index == challenge.next;
                let normal = challenge.normal(index);
                if next {
                    // Glow: wide soft band under a bright rim.
                    ring(
                        canvas,
                        &eye,
                        *centre,
                        normal,
                        RING_RADIUS * 1.04,
                        size,
                        [1.0, 0.78, 0.2, 0.28],
                        22.0 * scale,
                    );
                }
                let color = if next { RING_NEXT } else { RING };
                ring(
                    canvas,
                    &eye,
                    *centre,
                    normal,
                    RING_RADIUS,
                    size,
                    color,
                    if next { 9.0 } else { 5.0 } * scale,
                );
                ring(
                    canvas,
                    &eye,
                    *centre,
                    normal,
                    RING_RADIUS * 0.86,
                    size,
                    [color[0], color[1], color[2], 0.55],
                    2.5 * scale,
                );
                if next && !challenge.done {
                    direction_cue(canvas, &eye, *centre, normal, size, scale);
                    off_screen_arrow(canvas, &eye, *centre, size, scale);
                }
                if let (true, Some((pixel, _))) = (next, project(&eye, *centre, size)) {
                    let d = (*centre - position).length();
                    canvas.text(
                        pixel + vec2(0.0, -18.0 * scale),
                        20.0 * scale,
                        Align::Centre,
                        RING_NEXT,
                        &format!("{d:.0} متر"),
                    );
                }
            }
        }
        Mode::Bomber => {
            for (index, target) in challenge.targets.iter().enumerate() {
                let hit = challenge.hits & (1 << index) != 0;
                let color = if hit { GREEN } else { [1.0, 0.3, 0.2, 0.95] };
                // Bullseye: outer ring at the hit radius, then two inner rings and a cross.
                for (share, alpha) in [(1.0, 0.95), (2.0 / 3.0, 0.7), (1.0 / 3.0, 0.55)] {
                    ring(
                        canvas,
                        &eye,
                        *target,
                        DVec3::Z,
                        TARGET_RADIUS * share,
                        size,
                        [color[0], color[1], color[2], alpha],
                        if share == 1.0 { 5.0 } else { 2.5 } * scale,
                    );
                }
                let arm = TARGET_RADIUS * 0.2;
                segment(
                    canvas,
                    &eye,
                    *target - DVec3::X * arm,
                    *target + DVec3::X * arm,
                    size,
                    2.5 * scale,
                    color,
                );
                segment(
                    canvas,
                    &eye,
                    *target - DVec3::Y * arm,
                    *target + DVec3::Y * arm,
                    size,
                    2.5 * scale,
                    color,
                );
                if let Some((pixel, _)) = project(&eye, *target, size) {
                    let name = TARGET_NAMES.get(index).copied().unwrap_or("هدف");
                    canvas.text(
                        pixel + vec2(0.0, 26.0 * scale),
                        20.0 * scale,
                        Align::Centre,
                        color,
                        name,
                    );
                }
            }
            for bomb in &challenge.bombs {
                if let Some((pixel, _)) = project(&eye, bomb.position, size) {
                    canvas.circle(pixel, 5.0 * scale, 3.0 * scale, AMBER);
                }
            }
        }
        Mode::Landing => {
            let airport = session.airport();
            glide_slope(canvas, &eye, airport, size, scale);
            if challenge.took_off && challenge.landing_score.is_none() {
                let dev = approach_deviation(position, airport);
                if dev.along < AIM_ALONG + 200.0 {
                    deviation_indicator(canvas, dev.vertical, dev.across, size, scale);
                }
            }
        }
        _ => {}
    }

    let w = size.0 as f32;
    let lines: Vec<(String, Color)> = match challenge.mode {
        Mode::Race => {
            let course = challenge.course;
            let mut v = vec![
                (
                    format!(
                        "مسابقهٔ هوایی   {}   زمان {}",
                        COURSE_NAMES[course],
                        clock(challenge.time)
                    ),
                    WHITE,
                ),
                (
                    format!(
                        "حلقه {} از {}   •   زمان هدف {}",
                        challenge.next.min(challenge.rings.len()),
                        challenge.rings.len(),
                        clock(par_time(course))
                    ),
                    RING_NEXT,
                ),
            ];
            if challenge.missed > 0 && !challenge.done {
                v.push((format!("حلقه‌های از دست رفته: {}", challenge.missed), AMBER));
            }
            let (best, best_stars) = course_record(course);
            if let Some(best) = best.or(challenge.best) {
                v.push((
                    format!("بهترین زمان {}   {}", clock(best), star_text(best_stars)),
                    GREEN,
                ));
            }
            if challenge.done {
                let stars = challenge.stars.unwrap_or(1);
                let record = if challenge.new_record {
                    "   رکورد جدید!"
                } else {
                    ""
                };
                v.push((
                    format!("پایان مسابقه!   {}{record}", star_text(stars)),
                    GREEN,
                ));
                v.push(("مسابقهٔ بعدی مسیر تازه‌ای دارد".to_owned(), WHITE));
            }
            v
        }
        Mode::Landing => {
            let mut v = vec![("تیک‌آف و فرود".to_owned(), WHITE)];
            if !challenge.took_off {
                v.push((
                    "از باند برخیزید، دور بزنید و روی شیب ۳ درجه به منطقهٔ فرود بیایید".to_owned(),
                    AMBER,
                ));
            } else if let Some(report) = challenge.landing {
                v.push((
                    format!(
                        "{}   امتیاز {} از ۱۰۰   {}",
                        landing_rating(report.stars),
                        report.total,
                        star_text(report.stars)
                    ),
                    GREEN,
                ));
                v.push((
                    format!(
                        "سرعت عمودی {:.1} m/s ({:.0})   •   فاصله از خط مرکزی {:.1} m ({:.0})   •   محل فرود {:.0} m ({:.0})",
                        report.sink_rate,
                        report.sink,
                        report.across.abs(),
                        report.centreline,
                        report.along,
                        report.zone
                    ),
                    WHITE,
                ));
                let gear = if report.gear_down {
                    ""
                } else {
                    "   •   ارابهٔ فرود بالا بود!"
                };
                v.push((
                    format!(
                        "انحراف سمت {:.1}° ({:.0})   •   زاویهٔ غلت {:.1}° ({:.0}){gear}",
                        report.heading_error.abs(),
                        report.heading,
                        report.bank_angle.abs(),
                        report.bank
                    ),
                    WHITE,
                ));
            } else {
                let airport = session.airport();
                let dev = approach_deviation(position, airport);
                let vertical = if dev.vertical > 15.0 {
                    "بالاتر از شیب"
                } else if dev.vertical < -15.0 {
                    "پایین‌تر از شیب"
                } else {
                    "روی شیب"
                };
                let lateral = if dev.across > 8.0 {
                    "راستِ خط مرکزی"
                } else if dev.across < -8.0 {
                    "چپِ خط مرکزی"
                } else {
                    "روی خط مرکزی"
                };
                v.push((
                    format!(
                        "شیب ۳°: {vertical} ({:+.0} m)   •   {lateral} ({:+.0} m)   •   تا نقطهٔ فرود {:.1} km",
                        dev.vertical,
                        dev.across,
                        dev.to_aim.max(0.0) / 1000.0
                    ),
                    AMBER,
                ));
                v.push((
                    format!(
                        "چرخ {}  •  فلپ {}  •  آمادهٔ فرود",
                        if session.gear_down {
                            "پایین"
                        } else {
                            "بالا"
                        },
                        if session.flaps_down {
                            "پایین"
                        } else {
                            "بالا"
                        }
                    ),
                    AMBER,
                ));
            }
            v
        }
        Mode::Bomber => {
            let mut v = vec![
                ("مأموریت بمب‌افکن".to_owned(), WHITE),
                (
                    format!(
                        "هدف‌های نابودشده {} از {}  •  بمب باقی‌مانده {}  •  دکمهٔ موشک = رها کردن بمب",
                        challenge.destroyed(),
                        challenge.targets.len(),
                        challenge.bombs_left
                    ),
                    AMBER,
                ),
                (
                    format!(
                        "امتیاز دقت {} از {}",
                        challenge.bomb_points(),
                        challenge.targets.len() * 3
                    ),
                    WHITE,
                ),
            ];
            if challenge.done {
                let stars = challenge.bomb_stars();
                v.push((format!("پایان مأموریت   {}", star_text(stars)), GREEN));
            }
            v
        }
        Mode::Hypersonic => vec![
            ("آزمایش هایپرسونیک و فضا".to_owned(), WHITE),
            (
                format!(
                    "ماخ {:.2}  •  ارتفاع {:.1} کیلومتر",
                    player.air.mach,
                    player.state().altitude() / 1000.0
                ),
                BLUE,
            ),
            (
                format!(
                    "بیشترین ماخ {:.2}  •  بیشترین ارتفاع {:.1} کیلومتر",
                    challenge.best_mach,
                    challenge.best_altitude / 1000.0
                ),
                AMBER,
            ),
        ],
        _ => Vec::new(),
    };
    // Below the compass heading box, which ends near 96 px.
    let top = 112.0 * scale + safe_top;
    let height = 34.0 * scale * lines.len() as f32 + 12.0 * scale;
    canvas.bar(
        vec2(w * 0.5 - 330.0 * scale, top),
        vec2(w * 0.5 + 330.0 * scale, top + height),
        [0.0, 0.02, 0.05, 0.45],
    );
    for (i, (text, color)) in lines.iter().enumerate() {
        canvas.text(
            vec2(w * 0.5, top + 10.0 * scale + 34.0 * scale * i as f32),
            22.0 * scale,
            Align::Centre,
            *color,
            text,
        );
    }
}

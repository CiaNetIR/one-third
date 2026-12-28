//! Overlay of the challenge modes: checkpoint rings, targets and status.

use glam::{DVec3, Vec2, vec2};
use renderer::world_to_render;

use crate::challenge::{RING_RADIUS, clock};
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
    let n = normal.normalize_or(DVec3::X);
    let side = n.cross(DVec3::Z).normalize_or(DVec3::Y);
    let up = side.cross(n).normalize_or(DVec3::NEG_Z);
    let mut points = Vec::with_capacity(41);
    let mut visible = true;
    for k in 0..=40 {
        let a = std::f64::consts::TAU * k as f64 / 40.0;
        let p = centre + (side * a.cos() + up * a.sin()) * radius;
        match project(eye, p, size) {
            Some((pixel, _)) => points.push(pixel),
            None => visible = false,
        }
    }
    if visible && points.len() > 2 {
        canvas.path(&points, width, color);
    }
}

/// Draws the challenge overlay.
pub(crate) fn draw(canvas: &mut Canvas, session: &Session, size: (u32, u32)) {
    let Some(challenge) = &session.challenge else {
        return;
    };
    let eye = session.eye();
    let scale = size.1 as f32 / 1_080.0;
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
                let ahead = challenge
                    .rings
                    .get(index + 1)
                    .map_or(*centre - position, |next| *next - *centre);
                let next = index == challenge.next;
                let color = if next { RING_NEXT } else { RING };
                ring(
                    canvas,
                    &eye,
                    *centre,
                    ahead,
                    RING_RADIUS,
                    size,
                    color,
                    if next { 7.0 } else { 4.0 } * scale,
                );
                ring(
                    canvas,
                    &eye,
                    *centre,
                    ahead,
                    RING_RADIUS * 0.86,
                    size,
                    [color[0], color[1], color[2], 0.45],
                    2.0 * scale,
                );
                if let (true, Some((pixel, _))) = (next, project(&eye, *centre, size)) {
                    let d = (*centre - position).length();
                    canvas.text(
                        pixel + vec2(0.0, -18.0 * scale),
                        20.0 * scale,
                        Align::Centre,
                        RING_NEXT,
                        &format!("{d:.0} m"),
                    );
                }
            }
        }
        Mode::Bomber => {
            for (index, target) in challenge.targets.iter().enumerate() {
                let hit = challenge.hits & (1 << index) != 0;
                let color = if hit { GREEN } else { [1.0, 0.3, 0.2, 0.95] };
                ring(
                    canvas,
                    &eye,
                    *target,
                    DVec3::Z,
                    220.0,
                    size,
                    color,
                    5.0 * scale,
                );
            }
            for bomb in &challenge.bombs {
                if let Some((pixel, _)) = project(&eye, bomb.position, size) {
                    canvas.circle(pixel, 5.0 * scale, 3.0 * scale, AMBER);
                }
            }
        }
        Mode::Landing => {
            let airport = session.airport();
            for along in (300..3_000).step_by(300) {
                let (north, east) = airport.world(f64::from(along), 0.0);
                let ground = simulation::terrain::surface(north, east).max(0.0);
                if let Some((pixel, _)) =
                    project(&eye, DVec3::new(north, east, -ground - 1.0), size)
                {
                    canvas.circle(pixel, 4.0 * scale, 2.0 * scale, GREEN);
                }
            }
        }
        _ => {}
    }

    let w = size.0 as f32;
    let lines: Vec<(String, Color)> = match challenge.mode {
        Mode::Race => {
            let mut v = vec![
                (
                    format!("مسابقهٔ هوایی   زمان {}", clock(challenge.time)),
                    WHITE,
                ),
                (
                    format!(
                        "حلقه {} از {}",
                        challenge.next.min(challenge.rings.len()),
                        challenge.rings.len()
                    ),
                    RING_NEXT,
                ),
            ];
            if let Some(best) = challenge.best {
                v.push((format!("بهترین زمان {}", clock(best)), GREEN));
            }
            if challenge.done {
                v.push(("پایان مسابقه!".to_owned(), GREEN));
            }
            v
        }
        Mode::Landing => {
            let mut v = vec![("تیک‌آف و فرود".to_owned(), WHITE)];
            v.push(if !challenge.took_off {
                (
                    "از باند برخیزید، دور بزنید و روی خط مرکزی فرود بیایید".to_owned(),
                    AMBER,
                )
            } else if let Some(score) = challenge.landing_score {
                (format!("امتیاز فرود: {score} از ۱۰۰"), GREEN)
            } else {
                (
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
                )
            });
            v
        }
        Mode::Bomber => vec![
            ("مأموریت بمب‌افکن".to_owned(), WHITE),
            (
                format!(
                    "هدف‌های نابودشده {} از {}  •  موشک = رها کردن بمب",
                    challenge.destroyed(),
                    challenge.targets.len()
                ),
                AMBER,
            ),
        ],
        Mode::Hypersonic => vec![
            ("آزمایش هایپرسونیک و فضا".to_owned(), WHITE),
            (
                format!(
                    "ماخ {:.2}  •  ارتفاع {:.1} کیلومتر  •  سرعت نور با دکمهٔ سرعت نور",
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
    let top = 112.0 * scale;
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

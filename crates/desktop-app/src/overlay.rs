//! Vector drawing for the head-up display, the cockpit displays and the menus.

use bytemuck::{Pod, Zeroable};
use glam::{Vec2, vec2};

/// Colour with opacity, gamma encoded.
pub(crate) type Color = [f32; 4];

pub(crate) const GREEN: Color = [0.36, 1.0, 0.52, 0.95];
pub(crate) const DIM: Color = [0.55, 1.0, 0.66, 0.78];
pub(crate) const RED: Color = [1.0, 0.24, 0.18, 1.0];
pub(crate) const AMBER: Color = [1.0, 0.72, 0.22, 1.0];
pub(crate) const WHITE: Color = [0.95, 0.97, 1.0, 1.0];
pub(crate) const BLUE: Color = [0.45, 0.78, 1.0, 1.0];

/// Vertex of the overlay shader.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub(crate) struct Ink {
    position: [f32; 2],
    /// Distance from the centre line and half the line width.
    edge: [f32; 2],
    color: Color,
}

/// Room at the sides of a touch screen, as a share of its height.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct Margins {
    pub(crate) left: f32,
    pub(crate) right: f32,
}

/// Horizontal text anchor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Align {
    Left,
    Centre,
    Right,
}

/// Triangles in pixels, with the origin at the top left.
#[derive(Debug, Clone, Default)]
pub(crate) struct Canvas {
    vertices: Vec<Ink>,
    /// Width of text strokes relative to the text height.
    pub(crate) weight: f32,
    /// Opacity of the dark edge that keeps lines readable on a bright sky.
    pub(crate) shadow: f32,
}

impl Canvas {
    pub(crate) fn new() -> Self {
        Self {
            vertices: Vec::new(),
            weight: 0.13,
            shadow: 0.0,
        }
    }

    pub(crate) fn vertices(&self) -> &[Ink] {
        &self.vertices
    }

    /// Draws an anti-aliased line with square caps.
    pub(crate) fn line(&mut self, a: Vec2, b: Vec2, width: f32, color: Color) {
        if self.shadow > 0.0 {
            let dark = [0.0, 0.02, 0.03, self.shadow * color[3]];
            self.stroke(a, b, width * 1.35 + 1.2, dark);
        }
        self.stroke(a, b, width, color);
    }

    fn stroke(&mut self, a: Vec2, b: Vec2, width: f32, color: Color) {
        let along = (b - a).normalize_or(Vec2::X);
        let half = width * 0.5;
        let side = along.perp() * (half + 1.0);
        let (a, b) = (a - along * half * 0.8, b + along * half * 0.8);
        let vertex = |p: Vec2, d: f32| Ink {
            position: p.to_array(),
            edge: [d * (half + 1.0), half],
            color,
        };
        let quad = [
            vertex(a - side, -1.0),
            vertex(b - side, -1.0),
            vertex(b + side, 1.0),
            vertex(a + side, 1.0),
        ];
        self.vertices
            .extend([0, 1, 2, 0, 2, 3].map(|i: usize| quad[i]));
    }

    pub(crate) fn path(&mut self, points: &[Vec2], width: f32, color: Color) {
        for pair in points.windows(2) {
            self.line(pair[0], pair[1], width, color);
        }
    }

    /// Outlines a closed polygon.
    pub(crate) fn outline(&mut self, points: &[Vec2], width: f32, color: Color) {
        self.path(points, width, color);
        if let (Some(first), Some(last)) = (points.first(), points.last()) {
            self.line(*last, *first, width, color);
        }
    }

    /// Fills a convex polygon.
    pub(crate) fn fill(&mut self, points: &[Vec2], color: Color) {
        let vertex = |p: Vec2| Ink {
            position: p.to_array(),
            edge: [0.0, 9.0],
            color,
        };
        for i in 2..points.len() {
            self.vertices
                .extend([points[0], points[i - 1], points[i]].map(vertex));
        }
    }

    pub(crate) fn bar(&mut self, low: Vec2, high: Vec2, color: Color) {
        self.fill(
            &[low, vec2(high.x, low.y), high, vec2(low.x, high.y)],
            color,
        );
    }

    pub(crate) fn frame(&mut self, low: Vec2, high: Vec2, width: f32, color: Color) {
        let points = [low, vec2(high.x, low.y), high, vec2(low.x, high.y)];
        self.outline(&points, width, color);
    }

    /// Draws part of a circle; angles run clockwise from the top in radians.
    pub(crate) fn arc(
        &mut self,
        centre: Vec2,
        radius: f32,
        (from, to): (f32, f32),
        width: f32,
        color: Color,
    ) {
        let steps = ((to - from).abs() * radius.max(4.0).sqrt() * 1.4)
            .ceil()
            .max(3.0) as usize;
        let points: Vec<Vec2> = (0..=steps)
            .map(|i| {
                let a = from + (to - from) * i as f32 / steps as f32;
                centre + vec2(a.sin(), -a.cos()) * radius
            })
            .collect();
        self.path(&points, width, color);
    }

    pub(crate) fn circle(&mut self, centre: Vec2, radius: f32, width: f32, color: Color) {
        self.arc(centre, radius, (0.0, std::f32::consts::TAU), width, color);
    }

    /// Writes one line of text; `at` is the top of the capitals.
    pub(crate) fn text(&mut self, at: Vec2, height: f32, align: Align, color: Color, text: &str) {
        let unit = height / 6.0;
        let advance = unit * 5.9;
        let length = (text.chars().count() as f32 * advance - unit * 1.9).max(0.0);
        let mut x = at.x
            - match align {
                Align::Left => 0.0,
                Align::Centre => length * 0.5,
                Align::Right => length,
            };
        let width = (height * self.weight).max(1.1);
        for c in text.chars() {
            for stroke in glyph(c.to_ascii_uppercase()).split(' ') {
                let points: Vec<Vec2> = stroke
                    .as_bytes()
                    .chunks_exact(2)
                    .map(|p| {
                        vec2(
                            x + f32::from(p[0] - b'0') * unit,
                            at.y + f32::from(p[1] - b'0') * unit,
                        )
                    })
                    .collect();
                self.path(&points, width, color);
            }
            x += advance;
        }
    }
}

/// Strokes of a character on a grid 4 wide and 6 high, as pairs of digits.
fn glyph(c: char) -> &'static str {
    match c {
        'A' => "0602204246 0444",
        'B' => "00063645443303 334241303000",
        'C' => "4130100105163645",
        'D' => "00062644422000",
        'E' => "40000646 0333",
        'F' => "400006 0333",
        'G' => "41301001051636454323",
        'H' => "0006 4046 0343",
        'I' => "1030 2026 1636",
        'J' => "4045361605",
        'K' => "0006 4004 1346",
        'L' => "000646",
        'M' => "0600234046",
        'N' => "06004640",
        'O' | '0' => "100105163645413010",
        'P' => "06003041423303",
        'Q' => "100105163645413010 2446",
        'R' => "06003041423303 2346",
        'S' => "413010010213334445361605",
        'T' => "0040 2026",
        'U' => "000516364540",
        'V' => "002640",
        'W' => "0016233640",
        'X' => "0046 4006",
        'Y' => "002340 2326",
        'Z' => "00400646",
        '1' => "112026 1636",
        '2' => "01103041420646",
        '3' => "01103041423313 334445361605",
        '4' => "36300444",
        '5' => "400002324345361605",
        '6' => "4130100105163645443303",
        '7' => "004016",
        '8' => "100102133342413010 1304051636454433",
        '9' => "4313020110304145361605",
        '-' => "1333",
        '+' => "0343 2125",
        '=' => "0242 0444",
        '.' => "2526",
        ',' => "2516",
        ':' => "2122 2425",
        '/' => "0640",
        '%' => "0640 0010110100 3545463635",
        '(' => "30121436",
        ')' => "10323416",
        '[' => "30101636",
        ']' => "10303616",
        '\'' => "2021",
        '>' => "014305",
        '<' => "410345",
        '!' => "2024 2526",
        '&' => "46112031220405162644",
        '?' => "01103041422324 2526",
        '|' => "2026",
        '_' => "0646",
        _ => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glyphs_stay_on_the_grid() {
        for c in (' '..='~').chain(['0']) {
            for byte in glyph(c).bytes().filter(|b| *b != b' ') {
                assert!((b'0'..=b'6').contains(&byte), "{c}");
            }
        }
    }

    #[test]
    fn centred_text_is_centred() {
        let mut canvas = Canvas::new();
        canvas.text(vec2(100.0, 10.0), 12.0, Align::Centre, WHITE, "HHH");
        let xs = canvas.vertices().iter().map(|v| v.position[0]);
        let (low, high) = xs.fold((f32::MAX, f32::MIN), |(l, h), x| (l.min(x), h.max(x)));
        assert!(((low + high) / 2.0 - 100.0).abs() < 0.6, "{low} {high}");
    }

    #[test]
    fn a_line_covers_its_width() {
        let mut canvas = Canvas::new();
        canvas.line(vec2(0.0, 0.0), vec2(10.0, 0.0), 4.0, WHITE);
        assert_eq!(canvas.vertices().len(), 6);
        assert!(canvas.vertices().iter().all(|v| v.position[1].abs() <= 3.0));
    }
}

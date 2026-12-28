//! Vector drawing for the head-up display, the cockpit displays and the menus.

use bytemuck::{Pod, Zeroable};
use glam::{Vec2, vec2};

use crate::text::{self, Line};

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
    /// Distance from the centre line and half the line width. For letters: the
    /// place in the atlas, plus the strength in x, and minus one in y.
    edge: [f32; 2],
    color: Color,
}

/// Room at the sides of a touch screen, as a share of its height.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct Margins {
    pub(crate) left: f32,
    pub(crate) right: f32,
    /// Room under the status bar or the camera housing at the top.
    pub(crate) top: f32,
    /// Room above the home indicator at the bottom.
    pub(crate) bottom: f32,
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

    /// Fills a rectangle whose colour changes from top to bottom.
    pub(crate) fn gradient(&mut self, low: Vec2, high: Vec2, top: Color, bottom: Color) {
        let vertex = |x: f32, y: f32, color| Ink {
            position: [x, y],
            edge: [0.0, 9.0],
            color,
        };
        let (a, b) = (vertex(low.x, low.y, top), vertex(high.x, low.y, top));
        let (c, d) = (
            vertex(high.x, high.y, bottom),
            vertex(low.x, high.y, bottom),
        );
        self.vertices.extend([a, b, c, a, c, d]);
    }

    /// Writes one line of text; `at` is the top of the capitals.
    pub(crate) fn text(&mut self, at: Vec2, height: f32, align: Align, color: Color, text: &str) {
        let line = text::line(text);
        let font = text::font();
        let em = height / font.capital;
        let left = at.x
            - em * match align {
                Align::Left => 0.0,
                Align::Centre => line.width * 0.5,
                Align::Right => line.width,
            };
        let origin = vec2(left, at.y + height);
        // The first number tells the shader how strong the letters are.
        let strength = if self.weight > 0.14 { 2.0 } else { 0.0 };
        if self.shadow > 0.0 {
            let dark = [0.0, 0.02, 0.03, (self.shadow * 1.5).min(1.0) * color[3]];
            self.glyphs(&line, origin, em, 4.0, dark);
        }
        self.glyphs(&line, origin, em, strength, color);
    }

    fn glyphs(&mut self, line: &Line, origin: Vec2, em: f32, strength: f32, color: Color) {
        let font = text::font();
        for (id, at) in &line.glyphs {
            let Some(glyph) = font.glyph(*id) else {
                continue;
            };
            let at = origin + *at * em;
            let (low, high) = (at + glyph.low * em, at + glyph.high * em);
            let vertex = |x: f32, y: f32, u: f32, v: f32| Ink {
                position: [x, y],
                edge: [u + strength, -1.0 - v],
                color,
            };
            let (a, b) = (glyph.uv_low, glyph.uv_high);
            let quad = [
                vertex(low.x, low.y, a.x, a.y),
                vertex(high.x, low.y, b.x, a.y),
                vertex(high.x, high.y, b.x, b.y),
                vertex(low.x, high.y, a.x, b.y),
            ];
            self.vertices
                .extend([0, 1, 2, 0, 2, 3].map(|i: usize| quad[i]));
        }
    }

    /// Width of a line of text in pixels.
    pub(crate) fn text_width(height: f32, text: &str) -> f32 {
        text::line(text).width * height / text::font().capital
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn centred_text_is_centred() {
        let mut canvas = Canvas::new();
        canvas.text(vec2(100.0, 10.0), 12.0, Align::Centre, WHITE, "HHH");
        let xs = canvas.vertices().iter().map(|v| v.position[0]);
        let (low, high) = xs.fold((f32::MAX, f32::MIN), |(l, h), x| (l.min(x), h.max(x)));
        assert!(((low + high) / 2.0 - 100.0).abs() < 0.8, "{low} {high}");
    }

    #[test]
    fn a_line_covers_its_width() {
        let mut canvas = Canvas::new();
        canvas.line(vec2(0.0, 0.0), vec2(10.0, 0.0), 4.0, WHITE);
        assert_eq!(canvas.vertices().len(), 6);
        assert!(canvas.vertices().iter().all(|v| v.position[1].abs() <= 3.0));
    }
}

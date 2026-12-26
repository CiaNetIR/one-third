//! Persian and Latin text: bidirectional order, letter shaping and glyphs.
//!
//! A line is split into runs of one direction with the Unicode bidirectional
//! algorithm. HarfBuzz rules (rustybuzz) join the letters of each run with the
//! tables of the embedded Vazirmatn font. The glyphs are drawn from one atlas of
//! signed distances, which stays sharp at any size.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::{LazyLock, OnceLock};

use glam::{Vec2, vec2};
use rustybuzz::ttf_parser::{GlyphId, OutlineBuilder};
use rustybuzz::{Direction, Face, UnicodeBuffer};
use unicode_bidi::{BidiInfo, Level};

/// Subset of Vazirmatn Medium 33, SIL Open Font License (see fonts/OFL.txt).
/// Stored as Base64 text.
static FONT: LazyLock<Vec<u8>> =
    LazyLock::new(|| simulation::iran::decode(include_str!("fonts/Vazirmatn-Medium-subset.b64")));
/// Pixels of one em in the atlas.
const EM: f32 = 44.0;
/// Distance in pixels at which the signed distance saturates.
const SPREAD: f32 = 6.0;
/// Width of the atlas in pixels.
pub(crate) const ATLAS_WIDTH: usize = 1_024;
/// Lines kept after shaping.
const KEPT_LINES: usize = 2_048;

/// Box of a glyph around its origin in ems, y down, and its place in the atlas.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Glyph {
    pub(crate) low: Vec2,
    pub(crate) high: Vec2,
    pub(crate) uv_low: Vec2,
    pub(crate) uv_high: Vec2,
}

/// The font with its atlas.
pub(crate) struct Font {
    face: Face<'static>,
    glyphs: Vec<Option<Glyph>>,
    /// Signed distances; 128 is the outline and more is inside.
    pub(crate) atlas: Vec<u8>,
    pub(crate) atlas_height: usize,
    /// Height of a capital letter in ems.
    pub(crate) capital: f32,
}

/// One line in visual order, in ems from its left end on the baseline.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Line {
    pub(crate) glyphs: Vec<(u16, Vec2)>,
    pub(crate) width: f32,
}

#[derive(Default)]
struct Outline {
    segments: Vec<(Vec2, Vec2)>,
    start: Vec2,
    at: Vec2,
}

impl Outline {
    fn to(&mut self, p: Vec2) {
        if p != self.at {
            self.segments.push((self.at, p));
        }
        self.at = p;
    }
}

impl OutlineBuilder for Outline {
    fn move_to(&mut self, x: f32, y: f32) {
        self.start = vec2(x, -y);
        self.at = self.start;
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.to(vec2(x, -y));
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let (a, b, c) = (self.at, vec2(x1, -y1), vec2(x, -y));
        for i in 1..=6 {
            let t = i as f32 / 6.0;
            self.to(a.lerp(b, t).lerp(b.lerp(c, t), t));
        }
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let (a, b, c, d) = (self.at, vec2(x1, -y1), vec2(x2, -y2), vec2(x, -y));
        for i in 1..=8 {
            let t = i as f32 / 8.0;
            let (p, q, r) = (a.lerp(b, t), b.lerp(c, t), c.lerp(d, t));
            self.to(p.lerp(q, t).lerp(q.lerp(r, t), t));
        }
    }

    fn close(&mut self) {
        self.to(self.start);
    }
}

impl Outline {
    /// Distance to the outline, positive inside, by the non-zero rule.
    fn distance(&self, p: Vec2) -> f32 {
        let (mut nearest, mut winding) = (f32::MAX, 0);
        for &(a, b) in &self.segments {
            let along = b - a;
            let t = ((p - a).dot(along) / along.length_squared()).clamp(0.0, 1.0);
            nearest = nearest.min(p.distance_squared(a + along * t));
            if (a.y <= p.y) != (b.y <= p.y) {
                let side = along.perp_dot(p - a);
                if b.y > a.y && side > 0.0 {
                    winding += 1;
                } else if b.y <= a.y && side < 0.0 {
                    winding -= 1;
                }
            }
        }
        nearest.sqrt() * if winding == 0 { -1.0 } else { 1.0 }
    }
}

impl Font {
    fn new() -> Self {
        let face = Face::from_slice(&FONT, 0).expect("the embedded font is valid");
        let scale = EM / face.units_per_em() as f32;
        let mut glyphs = vec![None; usize::from(face.number_of_glyphs())];
        let mut atlas = Vec::new();
        let mut corner = (0_usize, 0_usize);
        let mut shelf = 0;
        for (id, slot) in glyphs.iter_mut().enumerate() {
            let mut outline = Outline::default();
            if face
                .outline_glyph(GlyphId(id as u16), &mut outline)
                .is_none()
            {
                continue;
            }
            for (a, b) in &mut outline.segments {
                (*a, *b) = (*a * scale, *b * scale);
            }
            let points = || outline.segments.iter().map(|(a, _)| *a);
            let low = points().fold(Vec2::MAX, Vec2::min).floor() - SPREAD;
            let high = points().fold(Vec2::MIN, Vec2::max).ceil() + SPREAD;
            let (w, h) = ((high.x - low.x) as usize, (high.y - low.y) as usize);
            if corner.0 + w > ATLAS_WIDTH {
                corner = (0, corner.1 + shelf + 1);
                shelf = 0;
            }
            shelf = shelf.max(h);
            atlas.resize(atlas.len().max((corner.1 + shelf) * ATLAS_WIDTH), 0_u8);
            for y in 0..h {
                for x in 0..w {
                    let p = low + vec2(x as f32 + 0.5, y as f32 + 0.5);
                    let value = 128.0 + outline.distance(p) / SPREAD * 127.0;
                    atlas[(corner.1 + y) * ATLAS_WIDTH + corner.0 + x] =
                        value.clamp(0.0, 255.0) as u8;
                }
            }
            let at = vec2(corner.0 as f32, corner.1 as f32);
            *slot = Some(Glyph {
                low: low / EM,
                high: high / EM,
                uv_low: at,
                uv_high: at + vec2(w as f32, h as f32),
            });
            corner.0 += w + 1;
        }
        let atlas_height = atlas.len() / ATLAS_WIDTH;
        let size = vec2(ATLAS_WIDTH as f32, atlas_height as f32);
        for glyph in glyphs.iter_mut().flatten() {
            glyph.uv_low /= size;
            glyph.uv_high /= size;
        }
        let capital = face
            .glyph_index('H')
            .and_then(|id| face.glyph_bounding_box(id))
            .map_or(0.7, |bounds| {
                f32::from(bounds.y_max) / face.units_per_em() as f32
            });
        Self {
            face,
            glyphs,
            atlas,
            atlas_height,
            capital,
        }
    }

    pub(crate) fn glyph(&self, id: u16) -> Option<&Glyph> {
        self.glyphs.get(usize::from(id))?.as_ref()
    }

    /// Orders and shapes one line.
    fn shape(&self, text: &str) -> Line {
        let unit = 1.0 / self.face.units_per_em() as f32;
        let mut line = Line::default();
        for (run, right_to_left) in visual_runs(text) {
            let mut buffer = UnicodeBuffer::new();
            buffer.push_str(run);
            buffer.guess_segment_properties();
            buffer.set_direction(if right_to_left {
                Direction::RightToLeft
            } else {
                Direction::LeftToRight
            });
            let shaped = rustybuzz::shape(&self.face, &[], buffer);
            for (info, place) in shaped.glyph_infos().iter().zip(shaped.glyph_positions()) {
                let offset = vec2(place.x_offset as f32, -place.y_offset as f32) * unit;
                let at = vec2(line.width, 0.0) + offset;
                line.glyphs.push((info.glyph_id as u16, at));
                line.width += place.x_advance as f32 * unit;
            }
        }
        line
    }
}

/// The font; the first call draws the atlas.
pub(crate) fn font() -> &'static Font {
    static SHARED: OnceLock<Font> = OnceLock::new();
    SHARED.get_or_init(Font::new)
}

/// Shapes a line, or returns it from a cache of recent lines.
pub(crate) fn line(text: &str) -> Rc<Line> {
    thread_local! {
        static LINES: RefCell<HashMap<String, Rc<Line>>> = RefCell::new(HashMap::new());
    }
    LINES.with_borrow_mut(|lines| {
        if let Some(line) = lines.get(text) {
            return Rc::clone(line);
        }
        if lines.len() >= KEPT_LINES {
            lines.clear();
        }
        let line = Rc::new(font().shape(&persian_digits(text)));
        lines.insert(text.to_owned(), Rc::clone(&line));
        line
    })
}

fn is_persian(c: char) -> bool {
    matches!(c, '\u{600}'..='\u{6FF}' | '\u{200C}')
}

/// Runs of one direction from left to right as they appear on the screen.
///
/// A line with any Persian letter reads from right to left as a whole.
fn visual_runs(text: &str) -> Vec<(&str, bool)> {
    let base = if text.chars().any(|c| is_persian(c) && !c.is_numeric()) {
        Level::rtl()
    } else {
        Level::ltr()
    };
    let info = BidiInfo::new(text, Some(base));
    let mut out = Vec::new();
    for paragraph in &info.paragraphs {
        let (levels, runs) = info.visual_runs(paragraph, paragraph.range.clone());
        out.extend(
            runs.into_iter()
                .map(|run| (&text[run.clone()], levels[run.start].is_rtl())),
        );
    }
    out
}

/// First character of a word whose digits stay Latin.
pub(crate) const VERBATIM: char = '\u{200E}';

/// Writes numbers with Persian digits, except in words with Latin letters.
pub(crate) fn persian_digits(text: &str) -> String {
    let mut out = String::with_capacity(text.len() * 2);
    for word in text.split_inclusive(' ') {
        // Addresses keep Latin digits, because people type them that way.
        if let Some(address) = word.strip_prefix(VERBATIM) {
            out.push_str(address);
            continue;
        }
        if word.contains(|c: char| c.is_ascii_alphabetic()) {
            out.push_str(word);
            continue;
        }
        let mut before = ' ';
        for c in word.chars() {
            out.push(match c {
                '0'..='9' => char::from_u32(c as u32 - '0' as u32 + '۰' as u32).unwrap_or(c),
                '.' if before.is_ascii_digit() => '٫',
                '%' => '٪',
                _ => c,
            });
            before = c;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(c: char) -> u16 {
        font()
            .face
            .glyph_index(c)
            .expect("the font has the letter")
            .0
    }

    fn ids(text: &str) -> Vec<u16> {
        line(text).glyphs.iter().map(|(id, _)| *id).collect()
    }

    #[test]
    fn letters_take_their_joined_forms() {
        // Alone, at the start, in the middle and at the end the letter ه differs.
        let alone = ids("ه")[0];
        let start = *ids("هم").last().expect("two letters");
        let middle = ids("مهم")[1];
        let end = ids("مه")[0];
        let mut forms = vec![alone, start, middle, end];
        forms.sort_unstable();
        forms.dedup();
        assert_eq!(forms.len(), 4, "{forms:?}");
    }

    #[test]
    fn letters_that_do_not_join_forwards_break_the_word() {
        // In «دم» the د does not connect, so م keeps its separate form.
        assert_eq!(ids("دم")[0], ids("م")[0]);
        assert_ne!(ids("بم")[0], ids("م")[0]);
    }

    #[test]
    fn a_zero_width_non_joiner_separates_letters_without_a_gap() {
        let joined = ids("میشود");
        let split = ids("می\u{200C}شود");
        assert_ne!(joined, split);
        let end_form = ids("می")[0];
        assert!(split.contains(&end_form));
        assert!(font().glyph(id('\u{200C}')).is_none(), "nothing is drawn");
    }

    #[test]
    fn lam_and_alef_form_a_ligature() {
        assert_eq!(ids("لا").len(), 1);
    }

    #[test]
    fn persian_lines_run_from_right_to_left() {
        let runs = visual_runs("گیت‌هاب: github.com/CiaNetIR/one-third");
        assert_eq!(runs[0], ("github.com/CiaNetIR/one-third", false));
        assert_eq!(runs[1], ("گیت‌هاب: ", true));
        // The first letter ends up at the right.
        let line = line("سلام");
        let right = line.glyphs.last().expect("glyphs");
        assert_eq!(right.0, *ids("سل").last().expect("glyphs"));
        assert!(right.1.x > 0.0);
    }

    #[test]
    fn numbers_keep_their_order_inside_persian_text() {
        let runs = visual_runs("موج ۱۲۵ آمد");
        assert_eq!(
            runs,
            [(" آمد", true), ("۱۲۵", false), ("موج ", true)],
            "words from right to left, digits from left to right"
        );
        let digits: Vec<u16> = "۱۲۵".chars().map(id).collect();
        let all = ids("موج ۱۲۵ آمد");
        assert!(all.windows(3).any(|w| w == digits));
    }

    #[test]
    fn latin_text_stays_from_left_to_right() {
        assert_eq!(visual_runs("AIR DOMINION"), [("AIR DOMINION", false)]);
        let runs = visual_runs("AIR DOMINION | فرمانروایی آسمان");
        assert_eq!(runs.last(), Some(&("AIR DOMINION", false)));
    }

    #[test]
    fn brackets_are_mirrored_around_persian_words() {
        assert_eq!(ids("(م)")[0], id('('), "it closes the text at the left");
    }

    #[test]
    fn digits_become_persian_outside_latin_words() {
        assert_eq!(persian_digits("سرعت 12.5"), "سرعت ۱۲٫۵");
        assert_eq!(persian_digits("80%"), "۸۰٪");
        assert_eq!(persian_digits("[F11] 3"), "[F11] ۳");
        assert_eq!(persian_digits("پایان."), "پایان.");
    }

    #[test]
    fn every_letter_of_the_interface_has_a_glyph() {
        // The sources with visible text, without their Latin code.
        let sources = [
            include_str!("menu.rs"),
            include_str!("hud.rs"),
            include_str!("game.rs"),
            include_str!("touch.rs"),
            include_str!("splash.rs"),
            include_str!("../../simulation/src/iran.rs"),
        ];
        for c in sources.concat().chars().filter(|c| is_persian(*c)) {
            assert!(font().face.glyph_index(c).is_some(), "{c:?} {:x}", c as u32);
            assert!(!matches!(c, 'ي' | 'ك'), "Arabic instead of Persian letter");
        }
    }

    #[test]
    fn the_atlas_is_small_and_filled() {
        let font = font();
        assert!(font.atlas_height <= 1_024, "{}", font.atlas_height);
        let glyph = font.glyph(id('H')).expect("H is drawn");
        assert!(glyph.uv_high.cmple(Vec2::ONE).all());
        assert!((0.6..0.85).contains(&font.capital));
        assert!(font.atlas.iter().any(|v| *v > 200));
    }
}

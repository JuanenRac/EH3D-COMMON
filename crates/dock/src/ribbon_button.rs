// =============================================================================
// EH3D-COMMON - crates/dock/src/ribbon_button.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The button of the ribbon the PHOENIX programs share: a drawing with its words, tall (the drawing over the words, on at most two lines) or short (the drawing and the words side
//! by side). It answers the pointer: it lights up and lifts its drawing when the pointer is over it, and sinks while it is pressed. The program keeps what a button does and what its
//! drawing is; this module only draws it, so every program has the same button. Built with the feature `gui`.

use crate::controls::Tint;
use crate::icons::Mark;
use crate::tokens::SMALL;
use egui::{
    Align, Color32, CornerRadius, FontId, Galley, Painter, Pos2, Rect, Response, Sense, Shape,
    Stroke, StrokeKind, Ui, Vec2,
};
use std::sync::Arc;

/// The height of a tall button, and of two short ones in a column.
pub const BUTTON_H: f32 = 62.0;
/// The height of a short button.
pub const SHORT_H: f32 = 30.0;
/// The narrowest tall button.
pub const BIG_MIN: f32 = 50.0;
/// The width the words of a tall button take before they go to a second line.
pub const BIG_WORDS: f32 = 64.0;
/// The widest name of a text without spaces that is kept on one line.
pub const ONE_LINE: f32 = 92.0;

/// How a button looks apart from its words.
#[derive(Debug, Clone, Copy)]
pub struct Face<'a> {
    /// The drawing, in a square of side 1.
    pub marks: &'a [Mark],
    /// The colour family of the drawing.
    pub tint: Tint,
    /// The main action of the window.
    pub primary: bool,
    /// In use now.
    pub on: bool,
    /// It opens a list: a little triangle is drawn in its corner.
    pub list: bool,
}

impl<'a> Face<'a> {
    /// An ordinary button that does not open a list.
    pub fn new(marks: &'a [Mark], tint: Tint) -> Face<'a> {
        Face {
            marks,
            tint,
            primary: false,
            on: false,
            list: false,
        }
    }
}

/// Paints a drawing in a square.
pub fn paint_marks(painter: &Painter, rect: Rect, marks: &[Mark], ink: Color32) {
    let side = rect.width().min(rect.height());
    let origin = rect.center() - Vec2::splat(side / 2.0);
    let at = |p: &[f32; 2]| Pos2::new(origin.x + p[0] * side, origin.y + p[1] * side);
    let stroke = Stroke::new((side / 12.0).max(1.2), ink);
    for mark in marks {
        match mark {
            Mark::Line(points) => {
                painter.add(Shape::line(points.iter().map(at).collect(), stroke));
            }
            Mark::Fill(points) => {
                painter.add(Shape::convex_polygon(
                    points.iter().map(at).collect(),
                    ink,
                    Stroke::NONE,
                ));
            }
            Mark::Ring(c, r) => {
                painter.circle_stroke(at(c), r * side, stroke);
            }
            Mark::Dot(c, r) => {
                painter.circle_filled(at(c), r * side, ink);
            }
        }
    }
}

/// Whether a text may be broken anywhere (Chinese and Japanese have no spaces between words).
pub fn breaks_anywhere(words: &str) -> bool {
    words.chars().any(|c| c >= '\u{2E80}')
}

/// The words of a tall button, centred, on at most two lines; a word of a language with spaces is never broken.
pub fn two_lines(ui: &Ui, words: &str) -> Arc<Galley> {
    let font = FontId::proportional(SMALL);
    let wide = |text: &str| {
        ui.painter()
            .layout_no_wrap(text.to_string(), font.clone(), Color32::PLACEHOLDER)
            .size()
            .x
    };
    let single = wide(words);
    let longest = words.split_whitespace().map(wide).fold(0.0_f32, f32::max);
    let anywhere = breaks_anywhere(words);
    let mut width = if single <= BIG_WORDS || (anywhere && single <= ONE_LINE) {
        single
    } else if anywhere {
        BIG_WORDS.max(single / 2.0 + SMALL)
    } else {
        longest.max(BIG_WORDS).max(single / 2.0)
    };
    loop {
        let mut job = egui::text::LayoutJob::simple(
            words.to_string(),
            font.clone(),
            Color32::PLACEHOLDER,
            width + 1.0,
        );
        job.halign = Align::Center;
        let galley = ui.painter().layout_job(job);
        if galley.rows.len() <= 2 || width >= single {
            return galley;
        }
        width += 6.0;
    }
}

/// The width of a tall button whose words are laid out as `galley`.
pub fn big_width(galley: &Galley, list: bool) -> f32 {
    let extra = if list { 8.0 } else { 0.0 };
    (galley.size().x + 10.0 + extra).max(BIG_MIN)
}

/// The width of a short button with these words.
pub fn short_width(ui: &Ui, words: &str, list: bool) -> f32 {
    let text = ui
        .painter()
        .layout_no_wrap(
            words.to_string(),
            FontId::proportional(SMALL),
            Color32::PLACEHOLDER,
        )
        .size()
        .x;
    text + 34.0 + if list { 8.0 } else { 0.0 }
}

/// The width of a column of buttons: the widest of them. Each is `(words, tall, list)`.
pub fn column_width(ui: &Ui, column: &[(&str, bool, bool)]) -> f32 {
    column
        .iter()
        .map(|&(words, tall, list)| {
            if tall {
                big_width(&two_lines(ui, words), list)
            } else {
                short_width(ui, words, list)
            }
        })
        .fold(0.0, f32::max)
}

/// The ground of a button as the pointer finds it; gives the colour of the drawing, the colour of the words, how far they are moved and how much the drawing grows.
fn ground(ui: &Ui, rect: Rect, response: &Response, face: &Face) -> (Color32, Color32, Vec2, f32) {
    let enabled = ui.is_enabled();
    let hovered = enabled && response.hovered();
    let down = enabled && response.is_pointer_button_down_on();
    let t = ui
        .ctx()
        .animate_bool_with_time(response.id.with("hover"), hovered, 0.12);
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let v = ui.visuals();
    let accent = v.hyperlink_color;
    let fill = if down {
        accent.gamma_multiply(0.45)
    } else if face.primary {
        accent.gamma_multiply(0.28 + 0.14 * t)
    } else if face.on {
        accent.gamma_multiply(0.20)
    } else {
        accent.gamma_multiply(0.16 * t)
    };
    let outline = if down {
        Stroke::new(2.0, accent)
    } else if face.on || face.primary || response.has_focus() {
        Stroke::new(1.0 + 0.5 * t, accent)
    } else {
        Stroke::new(1.0, accent.gamma_multiply(t))
    };
    let shown = if down { rect.shrink(1.0) } else { rect };
    ui.painter().rect(
        shown,
        CornerRadius::same(6),
        fill,
        outline,
        StrokeKind::Inside,
    );
    let (ink, text) = if enabled {
        (face.tint.colour(v), v.strong_text_color())
    } else {
        let faint = v.strong_text_color().gamma_multiply(0.4);
        (faint, faint)
    };
    let shift = if down {
        Vec2::new(0.0, 1.5)
    } else {
        Vec2::new(0.0, -t)
    };
    (ink, text, shift, if down { -1.0 } else { 2.0 * t })
}

/// The little triangle of a button that opens a list.
fn list_mark(ui: &Ui, at: Pos2, ink: Color32) {
    ui.painter().add(Shape::convex_polygon(
        vec![
            at + Vec2::new(-3.5, -2.0),
            at + Vec2::new(3.5, -2.0),
            at + Vec2::new(0.0, 2.5),
        ],
        ink,
        Stroke::NONE,
    ));
}

/// A tall button: the drawing over its words. `width` is the least width (0 for what the words need).
pub fn tall(ui: &mut Ui, face: &Face, words: &str, width: f32) -> Response {
    let galley = two_lines(ui, words);
    let size = Vec2::new(width.max(big_width(&galley, face.list)), BUTTON_H);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let (ink, text, shift, grow) = ground(ui, rect, &response, face);
    let icon = Rect::from_center_size(
        Pos2::new(rect.center().x, rect.top() + 17.0) + shift,
        Vec2::splat(24.0 + grow),
    );
    paint_marks(ui.painter(), icon, face.marks, ink);
    // two lines start under the drawing; one line sits in the middle of their room
    let lines = galley.rows.len().max(1) as f32;
    let top = rect.top() + 31.0 + (2.0 - lines).max(0.0) * 6.0;
    ui.painter()
        .galley(Pos2::new(rect.center().x, top) + shift, galley, text);
    if face.list {
        list_mark(ui, Pos2::new(rect.right() - 8.0, rect.top() + 10.0), text);
    }
    response
}

/// A short button: the drawing with its words beside it, `width` wide.
pub fn short(ui: &mut Ui, face: &Face, words: &str, width: f32) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, SHORT_H), Sense::click());
    let (ink, text, shift, grow) = ground(ui, rect, &response, face);
    let icon = Rect::from_center_size(
        Pos2::new(rect.left() + 15.0, rect.center().y) + shift,
        Vec2::splat(16.0 + grow),
    );
    paint_marks(ui.painter(), icon, face.marks, ink);
    let galley = ui.painter().layout_no_wrap(
        words.to_string(),
        FontId::proportional(SMALL),
        Color32::PLACEHOLDER,
    );
    let at = Pos2::new(rect.left() + 28.0, rect.center().y - galley.size().y / 2.0);
    ui.painter().galley(at + shift, galley, text);
    if face.list {
        list_mark(ui, Pos2::new(rect.right() - 7.0, rect.center().y), text);
    }
    response
}

/// Tells a screen reader what a button is.
pub fn named(ui: &Ui, response: &Response, words: &str) {
    let enabled = ui.is_enabled();
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, words));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::about::Phoenix;
    use crate::icons::Icon;
    use crate::tokens::ThemeMode;

    fn draw(words: &str, narrow: bool) -> (f32, f32, bool) {
        let ctx = egui::Context::default();
        crate::style::apply(&ctx, Phoenix::Cad, ThemeMode::Dark);
        let mut sizes = (0.0, 0.0, false);
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            let mut face = Face::new(Icon::Save.marks(), Tint::Amber);
            face.list = narrow;
            let t = tall(ui, &face, words, 0.0);
            let width = short_width(ui, words, narrow);
            let s = short(ui, &face, words, width);
            sizes = (t.rect.width(), s.rect.width(), t.clicked() || s.clicked());
        });
        out.textures_delta.clear();
        sizes
    }

    #[test]
    fn the_buttons_draw_with_the_size_their_words_need_and_nothing_acts_by_itself() {
        let (tall_w, short_w, clicked) = draw("Save", false);
        assert!(tall_w >= BIG_MIN);
        assert!(short_w > 34.0);
        assert!(!clicked);
    }

    #[test]
    fn a_button_that_opens_a_list_is_wider_than_one_that_does_not() {
        let (plain, short_plain, _) = draw("Export", false);
        let (list, short_list, _) = draw("Export", true);
        assert!(list >= plain);
        assert!((short_list - short_plain - 8.0).abs() < 0.01);
    }

    #[test]
    fn long_words_go_to_two_lines_and_chinese_stays_on_one() {
        let ctx = egui::Context::default();
        crate::style::apply(&ctx, Phoenix::Cad, ThemeMode::Light);
        let mut rows = (0, 0);
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            rows = (
                two_lines(ui, "Export every layer as a file").rows.len(),
                two_lines(ui, "导出").rows.len(),
            );
        });
        out.textures_delta.clear();
        assert_eq!(rows.0, 2);
        assert_eq!(rows.1, 1);
        assert!(breaks_anywhere("导出") && !breaks_anywhere("Export"));
    }

    #[test]
    fn a_column_is_as_wide_as_its_widest_button() {
        let ctx = egui::Context::default();
        crate::style::apply(&ctx, Phoenix::Cad, ThemeMode::Dark);
        let mut widths = (0.0, 0.0, 0.0);
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            widths = (
                column_width(ui, &[("A", false, false)]),
                column_width(ui, &[("A much longer name", false, false)]),
                column_width(
                    ui,
                    &[("A", false, false), ("A much longer name", false, false)],
                ),
            );
        });
        out.textures_delta.clear();
        assert!(widths.1 > widths.0);
        assert!((widths.2 - widths.1).abs() < 0.01);
    }
}

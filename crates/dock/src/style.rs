// =============================================================================
// EH3D-COMMON - crates/dock/src/style.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The look the programs share, drawn with egui: [`apply`] sets the colours, the sizes of the text and the spacing of a whole window, and
//! the pieces below (tool bar, status bar, headings, forms, tables, empty pages and dialogs) are what the panels are made of. A program
//! that never calls [`apply`] looks as it did before.

use crate::about::Phoenix;
use crate::gui::{accent_visuals, primary_button};
use crate::icons::{Icon, Mark};
use crate::palette::Rgb;
use crate::tokens::{ThemeMode, Tokens, BODY, HEADING, ICON, MONO, SMALL, TOOL};
use egui::{
    Align2, Color32, CornerRadius, FontFamily, FontId, Id, Margin, Pos2, Response, RichText, Sense,
    Shape, Stroke, StrokeKind, TextStyle, Ui, Vec2,
};

fn col([r, g, b]: Rgb) -> Color32 {
    Color32::from_rgb(r, g, b)
}

/// Where the context remembers that this look was applied.
fn mark_id() -> Id {
    Id::unique("eh3d_shared_style")
}

/// Whether [`apply`] was called on this window.
pub fn is_applied(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<bool>(mark_id())).unwrap_or(false)
}

/// The colours of the look that these visuals are of.
pub fn tokens_of(v: &egui::Visuals) -> Tokens {
    if v.dark_mode {
        ThemeMode::Dark.tokens()
    } else {
        ThemeMode::Light.tokens()
    }
}

/// The visuals of a look with the accents of a program.
pub fn visuals(program: Phoenix, mode: ThemeMode) -> egui::Visuals {
    let t = mode.tokens();
    let mut v = match mode {
        ThemeMode::Dark => egui::Visuals::dark(),
        ThemeMode::Light => egui::Visuals::light(),
    };
    v.panel_fill = col(t.panel);
    v.window_fill = col(t.window);
    v.extreme_bg_color = col(t.field);
    v.faint_bg_color = col(t.stripe);
    v.code_bg_color = col(t.field);
    v.weak_text_color = Some(col(t.dim));
    v.warn_fg_color = col(t.warn);
    v.error_fg_color = col(t.bad);
    v.window_stroke = Stroke::new(1.0, col(t.border));
    v.window_corner_radius = CornerRadius::same(8);
    v.menu_corner_radius = CornerRadius::same(6);
    let states = [
        (&mut v.widgets.noninteractive, t.chrome),
        (&mut v.widgets.inactive, t.control),
        (&mut v.widgets.hovered, t.hover),
        (&mut v.widgets.active, t.pressed),
        (&mut v.widgets.open, t.pressed),
    ];
    for (w, fill) in states {
        w.bg_fill = col(fill);
        w.weak_bg_fill = col(fill);
        w.bg_stroke = Stroke::new(1.0, col(t.border));
        w.fg_stroke = Stroke::new(1.0, col(t.text));
        w.corner_radius = CornerRadius::same(4);
    }
    accent_visuals(program, &mut v);
    v
}

/// Sets the look of a whole window: colours, text sizes and spacing. Calling it again changes the look.
pub fn apply(ctx: &egui::Context, program: Phoenix, mode: ThemeMode) {
    let mut style = egui::Style {
        visuals: visuals(program, mode),
        ..egui::Style::default()
    };
    let prop = |size| FontId::new(size, FontFamily::Proportional);
    style.text_styles = [
        (TextStyle::Small, prop(SMALL)),
        (TextStyle::Body, prop(BODY)),
        (TextStyle::Button, prop(BODY)),
        (TextStyle::Heading, prop(HEADING)),
        (
            TextStyle::Monospace,
            FontId::new(MONO, FontFamily::Monospace),
        ),
    ]
    .into();
    style.spacing.item_spacing = Vec2::new(8.0, 6.0);
    style.spacing.button_padding = Vec2::new(8.0, 3.0);
    style.spacing.interact_size.y = 24.0;
    style.spacing.window_margin = Margin::same(14);
    style.spacing.menu_margin = Margin::same(6);
    style.spacing.indent = 16.0;
    let which = match mode {
        ThemeMode::Dark => egui::Theme::Dark,
        ThemeMode::Light => egui::Theme::Light,
    };
    ctx.set_theme(which);
    ctx.set_style_of(which, style);
    ctx.data_mut(|d| d.insert_temp(mark_id(), true));
}

/// Paints the drawing of a tool in a square.
pub fn paint_icon(painter: &egui::Painter, rect: egui::Rect, icon: Icon, ink: Color32) {
    let side = rect.width().min(rect.height());
    let origin = rect.center() - Vec2::splat(side / 2.0);
    let at = |p: &[f32; 2]| Pos2::new(origin.x + p[0] * side, origin.y + p[1] * side);
    let stroke = Stroke::new((side / 13.0).max(1.0), ink);
    for mark in icon.marks() {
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

fn tool(
    ui: &mut Ui,
    icon: Icon,
    words: &str,
    show_words: bool,
    on: bool,
    enabled: bool,
) -> Response {
    let enabled = enabled && ui.is_enabled();
    let font = FontId::proportional(BODY);
    let ink_text = ui.visuals().widgets.inactive.fg_stroke.color;
    let galley = show_words.then(|| {
        ui.painter()
            .layout_no_wrap(words.to_string(), font, Color32::PLACEHOLDER)
    });
    let width = match &galley {
        Some(g) => ICON + g.size().x + 18.0,
        None => TOOL,
    };
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, TOOL), sense);
    let v = ui.visuals();
    let fill = if on {
        v.selection.bg_fill
    } else if enabled && response.is_pointer_button_down_on() {
        v.widgets.active.bg_fill
    } else if enabled && response.hovered() {
        v.widgets.hovered.bg_fill
    } else {
        Color32::TRANSPARENT
    };
    let ink = if !enabled {
        v.weak_text_color().gamma_multiply(0.6)
    } else if on {
        v.selection.stroke.color
    } else {
        ink_text
    };
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(4), fill);
    if response.has_focus() {
        painter.rect_stroke(
            rect,
            CornerRadius::same(4),
            v.selection.stroke,
            StrokeKind::Inside,
        );
    }
    let left = if show_words {
        rect.left() + 6.0
    } else {
        rect.center().x - ICON / 2.0
    };
    let square = egui::Rect::from_min_size(
        Pos2::new(left, rect.center().y - ICON / 2.0),
        Vec2::splat(ICON),
    );
    paint_icon(painter, square, icon, ink);
    if let Some(g) = galley {
        let pos = Pos2::new(square.right() + 6.0, rect.center().y - g.size().y / 2.0);
        painter.galley(pos, g, ink);
    }
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, words));
    if show_words {
        response
    } else {
        response.on_hover_text(words)
    }
}

/// A button of a tool bar with only its drawing; `words` is shown under the pointer and read aloud. `on` marks a tool in use.
pub fn tool_button(ui: &mut Ui, icon: Icon, words: &str, on: bool, enabled: bool) -> bool {
    tool(ui, icon, words, false, on, enabled).clicked()
}

/// A button of a tool bar with its drawing and its words.
pub fn tool_button_labelled(ui: &mut Ui, icon: Icon, words: &str, on: bool, enabled: bool) -> bool {
    tool(ui, icon, words, true, on, enabled).clicked()
}

/// The line between two families of tools.
pub fn tool_separator(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(5.0, TOOL), Sense::hover());
    ui.painter().vline(
        rect.center().x,
        rect.shrink(5.0).y_range(),
        ui.visuals().widgets.noninteractive.bg_stroke,
    );
}

fn bar_frame(ui: &Ui, y: i8) -> egui::Frame {
    egui::Frame::NONE
        .fill(ui.visuals().widgets.noninteractive.bg_fill)
        .inner_margin(Margin::symmetric(8, y))
}

/// The tool bar under the menu bar. It goes to a second row when the window is narrow.
pub fn tool_bar(ui: &mut Ui, id: &'static str, add: impl FnOnce(&mut Ui)) {
    let frame = bar_frame(ui, 4);
    egui::Panel::top(id).frame(frame).show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            add(ui);
        });
    });
}

/// The status bar at the foot of the window.
pub fn status_bar(ui: &mut Ui, id: &'static str, add: impl FnOnce(&mut Ui)) {
    let frame = bar_frame(ui, 3);
    egui::Panel::bottom(id).frame(frame).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            add(ui);
        });
    });
}

/// How a word of a status reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    /// An ordinary word.
    Plain,
    /// A word that matters less.
    Dim,
    /// All is well.
    Good,
    /// Attention.
    Warn,
    /// Something is wrong.
    Bad,
}

/// The colour of a tone in the look in use.
pub fn tone_colour(v: &egui::Visuals, tone: Tone) -> Color32 {
    let t = tokens_of(v);
    col(match tone {
        Tone::Plain => t.text,
        Tone::Dim => t.dim,
        Tone::Good => t.good,
        Tone::Warn => t.warn,
        Tone::Bad => t.bad,
    })
}

/// A word with the colour of its tone.
pub fn toned(ui: &mut Ui, tone: Tone, words: impl Into<String>) -> Response {
    let colour = tone_colour(ui.visuals(), tone);
    ui.label(RichText::new(words.into()).color(colour))
}

/// A heading inside a panel: a mark in the colour of the program, the words and a rule to the edge.
pub fn section(ui: &mut Ui, words: &str) {
    ui.add_space(6.0);
    let accent = ui.visuals().hyperlink_color;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let (rect, _) = ui.allocate_exact_size(Vec2::new(3.0, 14.0), Sense::hover());
        ui.painter()
            .rect_filled(rect, CornerRadius::same(1), accent);
        ui.label(RichText::new(words).strong());
        let (rest, _) = ui.allocate_exact_size(
            Vec2::new(ui.available_width().max(0.0), 14.0),
            Sense::hover(),
        );
        ui.painter().hline(
            rest.x_range(),
            rest.center().y,
            ui.visuals().widgets.noninteractive.bg_stroke,
        );
    });
    ui.add_space(2.0);
}

/// A form: names in one column and what is typed in the other, aligned. Each row is [`field`] or a name, a widget and `ui.end_row()`.
pub fn form(ui: &mut Ui, id: &str, add: impl FnOnce(&mut Ui)) {
    egui::Grid::new(id)
        .num_columns(2)
        .spacing(Vec2::new(10.0, 6.0))
        .show(ui, add);
}

/// A row of a [`form`].
pub fn field<R>(ui: &mut Ui, name: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.label(RichText::new(name).weak());
    let r = add(ui);
    ui.end_row();
    r
}

/// A table with a heading row and striped rows. `rows` fills the cells and calls `ui.end_row()` after each row.
pub fn table(ui: &mut Ui, id: &str, headings: &[&str], rows: impl FnOnce(&mut Ui)) {
    egui::Grid::new(id)
        .num_columns(headings.len())
        .striped(true)
        .spacing(Vec2::new(14.0, 5.0))
        .show(ui, |ui| {
            for h in headings {
                ui.label(RichText::new(*h).small().strong());
            }
            ui.end_row();
            rows(ui);
        });
}

/// What a panel shows when it has nothing yet: a drawing, what it is for, what to do, and a main button that does it. The answer is
/// whether the button was pressed.
pub fn empty_state(
    ui: &mut Ui,
    program: Phoenix,
    icon: Icon,
    title: &str,
    hint: &str,
    action: Option<&str>,
) -> bool {
    let mut pressed = false;
    ui.vertical_centered(|ui| {
        ui.add_space((ui.available_height() * 0.18).clamp(8.0, 80.0));
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(44.0), Sense::hover());
        let faint = ui.visuals().weak_text_color();
        paint_icon(ui.painter(), rect, icon, faint);
        ui.add_space(8.0);
        ui.label(RichText::new(title).heading());
        ui.label(RichText::new(hint).weak());
        if let Some(words) = action {
            ui.add_space(10.0);
            pressed = ui.add(primary_button(program, words)).clicked();
        }
    });
    pressed
}

/// What was done with a dialog this frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialogAnswer {
    /// The main button.
    Ok,
    /// The other button, or the Escape key.
    Cancel,
}

/// A dialog in the middle of the window with its two buttons at the foot on the right. `ok_enabled` turns the main button off.
#[allow(clippy::too_many_arguments)]
pub fn dialog(
    ctx: &egui::Context,
    program: Phoenix,
    title: &str,
    ok: &str,
    cancel: &str,
    ok_enabled: bool,
    add: impl FnOnce(&mut Ui),
) -> Option<DialogAnswer> {
    let mut answer = None;
    egui::Window::new(title)
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.set_min_width(360.0);
            add(ui);
            ui.add_space(8.0);
            ui.separator();
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add_enabled(ok_enabled, primary_button(program, ok))
                    .clicked()
                {
                    answer = Some(DialogAnswer::Ok);
                }
                if ui.button(cancel).clicked() {
                    answer = Some(DialogAnswer::Cancel);
                }
            });
        });
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        answer = Some(DialogAnswer::Cancel);
    }
    answer
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::palette::{contrast, TEXT_CONTRAST};

    fn rgb(c: Color32) -> Rgb {
        [c.r(), c.g(), c.b()]
    }

    #[test]
    fn the_look_of_every_program_reads_in_both_modes_and_is_remembered() {
        let ctx = egui::Context::default();
        assert!(!is_applied(&ctx));
        for program in Phoenix::ALL {
            for mode in ThemeMode::ALL {
                apply(&ctx, program, mode);
                let v = ctx.global_style().visuals.clone();
                assert_eq!(v.dark_mode, mode == ThemeMode::Dark);
                assert_eq!(tokens_of(&v), mode.tokens());
                let ground = rgb(v.panel_fill);
                for ink in [
                    v.widgets.inactive.fg_stroke.color,
                    v.widgets.active.fg_stroke.color,
                    v.hyperlink_color,
                ] {
                    assert!(
                        contrast(rgb(ink), ground) >= TEXT_CONTRAST,
                        "{program:?} {mode:?} {ink:?}"
                    );
                }
            }
        }
        assert!(is_applied(&ctx));
    }

    #[test]
    fn the_pieces_of_the_look_draw() {
        let ctx = egui::Context::default();
        apply(&ctx, Phoenix::Cad, ThemeMode::Light);
        let mut pressed = false;
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            tool_bar(ui, "tools", |ui| {
                for icon in Icon::ALL {
                    pressed |= tool_button(ui, *icon, "words", false, true);
                }
                tool_separator(ui);
                pressed |= tool_button_labelled(ui, Icon::Save, "Save", true, false);
            });
            status_bar(ui, "status", |ui| {
                toned(ui, Tone::Good, "ready");
            });
            section(ui, "Heading");
            form(ui, "form", |ui| {
                field(ui, "name", |ui| ui.label("value"));
            });
            table(ui, "table", &["a", "b"], |ui| {
                ui.label("1");
                ui.label("2");
                ui.end_row();
            });
            pressed |= empty_state(
                ui,
                Phoenix::Cad,
                Icon::Open,
                "Nothing",
                "Open",
                Some("Open"),
            );
            let ctx = ui.ctx().clone();
            let answer = dialog(&ctx, Phoenix::Cad, "Title", "OK", "Cancel", true, |ui| {
                ui.label("body");
            });
            pressed |= answer.is_some();
        });
        out.textures_delta.clear();
        assert!(!pressed);
    }
}

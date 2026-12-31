// =============================================================================
// EH3D-COMMON - crates/dock/src/controls.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The compact controls of a professional window, drawn with egui over the look of [`crate::style`]: a ribbon of captioned groups of
//! tools, tools that open a list, a switch, and the way a function that does not exist yet is shown (visible, off and saying so, never a
//! control that seems to work and does nothing).

use crate::icons::Icon;
use crate::style::{paint_icon, tokens_of, tool_button};
use crate::tokens::ThemeMode;
use crate::tokens::{ICON, SMALL, TOOL};
use egui::{Color32, CornerRadius, Layout, Response, RichText, Sense, Stroke, Ui, Vec2};

use crate::texts::Text8;

/// What is said of a function that does not exist yet, in the order of [`Text8`].
pub const NOT_AVAILABLE: Text8 = Text8([
    "Not available yet",
    "Aún no disponible",
    "Non ancora disponibile",
    "Noch nicht verfügbar",
    "Pas encore disponible",
    "Ainda não disponível",
    "尚未提供",
    "まだ利用できません",
]);

const GAP: f32 = 2.0;

/// The width of a group of `slots` tools under `caption_width` of words.
pub fn group_width(slots: usize, caption_width: f32) -> f32 {
    let slots = slots.max(1) as f32;
    (slots * TOOL + (slots - 1.0) * GAP).max(caption_width)
}

/// A group of a ribbon: `slots` tools in a row and what they are for under them. The group goes to the next row as a whole.
pub fn group(ui: &mut Ui, caption: &str, slots: usize, add: impl FnOnce(&mut Ui)) {
    let words = ui.painter().layout_no_wrap(
        caption.to_string(),
        egui::FontId::proportional(SMALL),
        ui.visuals().weak_text_color(),
    );
    let size = Vec2::new(group_width(slots, words.size().x), TOOL + SMALL + 5.0);
    ui.allocate_ui_with_layout(size, Layout::top_down(egui::Align::Min), |ui| {
        ui.set_min_size(size);
        ui.spacing_mut().item_spacing = Vec2::new(GAP, 1.0);
        ui.horizontal(add);
        ui.vertical_centered(|ui| {
            ui.label(RichText::new(caption).small().weak());
        });
    });
    let (rect, _) = ui.allocate_exact_size(Vec2::new(7.0, size.y), Sense::hover());
    ui.painter().vline(
        rect.center().x,
        rect.shrink(4.0).y_range(),
        ui.visuals().widgets.noninteractive.bg_stroke,
    );
}

/// The ribbon under the menu bar: groups made with [`group`], in as many rows as the window needs.
pub fn ribbon(ui: &mut Ui, id: &'static str, add: impl FnOnce(&mut Ui)) {
    let frame = egui::Frame::NONE
        .fill(ui.visuals().widgets.noninteractive.bg_fill)
        .inner_margin(egui::Margin::symmetric(8, 3));
    egui::Panel::top(id).frame(frame).show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(0.0, 3.0);
            add(ui);
        });
    });
}

/// The colour of the drawing of a button: each family of tools has its own, so that it is found at a glance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tint {
    /// The colour of the text.
    Plain,
    /// The colour of the program.
    Accent,
    /// Files and what is read.
    Amber,
    /// What is made or accepted.
    Green,
    /// Geometry.
    Blue,
    /// Parts and assemblies.
    Violet,
    /// What takes away.
    Red,
}

impl Tint {
    /// Every tint.
    pub const ALL: [Tint; 7] = [
        Tint::Plain,
        Tint::Accent,
        Tint::Amber,
        Tint::Green,
        Tint::Blue,
        Tint::Violet,
        Tint::Red,
    ];

    /// The colour in the look in use.
    pub fn colour(self, v: &egui::Visuals) -> Color32 {
        let dark = tokens_of(v) == ThemeMode::Dark.tokens();
        let pick = |on_dark: [u8; 3], on_light: [u8; 3]| {
            let [r, g, b] = if dark { on_dark } else { on_light };
            Color32::from_rgb(r, g, b)
        };
        match self {
            Tint::Plain => v.widgets.inactive.fg_stroke.color,
            Tint::Accent => v.hyperlink_color,
            Tint::Amber => pick([240, 184, 80], [150, 94, 0]),
            Tint::Green => pick([108, 204, 128], [24, 120, 60]),
            Tint::Blue => pick([104, 180, 250], [20, 96, 176]),
            Tint::Violet => pick([186, 156, 250], [110, 70, 180]),
            Tint::Red => pick([250, 128, 118], [180, 40, 40]),
        }
    }
}

/// The width of a big button without long words.
pub const BIG_WIDTH: f32 = 54.0;
/// The height of a big button: a drawing and one line of words under it.
pub const BIG_HEIGHT: f32 = 48.0;

/// A big button: a large drawing with its name under it. The main action of a window is filled with the colour of the program.
#[derive(Debug, Clone, Copy)]
pub struct Big<'a> {
    /// The drawing.
    pub icon: Icon,
    /// The name under it.
    pub words: &'a str,
    /// The colour of the drawing.
    pub tint: Tint,
    /// The main action.
    pub primary: bool,
    /// In use now.
    pub on: bool,
    /// Can be pressed.
    pub enabled: bool,
}

impl<'a> Big<'a> {
    /// An ordinary big button that can be pressed.
    pub fn new(icon: Icon, words: &'a str, tint: Tint) -> Big<'a> {
        Big {
            icon,
            words,
            tint,
            primary: false,
            on: false,
            enabled: true,
        }
    }

    /// Draws it and gives what the pointer did.
    pub fn show(self, ui: &mut Ui) -> Response {
        let enabled = self.enabled && ui.is_enabled();
        let font = egui::FontId::proportional(SMALL);
        let words = ui
            .painter()
            .layout_no_wrap(self.words.to_string(), font, Color32::PLACEHOLDER);
        let size = Vec2::new((words.size().x + 8.0).max(BIG_WIDTH), BIG_HEIGHT);
        let sense = if enabled {
            Sense::click()
        } else {
            Sense::hover()
        };
        let (rect, response) = ui.allocate_exact_size(size, sense);
        let v = ui.visuals();
        let fill = if self.primary && enabled {
            v.selection.bg_fill
        } else if self.on {
            v.widgets.active.bg_fill
        } else if enabled && response.hovered() {
            v.widgets.hovered.bg_fill
        } else {
            Color32::TRANSPARENT
        };
        let (ink, text) = if !enabled {
            let faint = v.weak_text_color().gamma_multiply(0.6);
            (faint, faint)
        } else if self.primary {
            (v.selection.stroke.color, v.selection.stroke.color)
        } else {
            (self.tint.colour(v), v.widgets.inactive.fg_stroke.color)
        };
        let outline = if self.on || response.has_focus() {
            v.selection.stroke
        } else {
            Stroke::NONE
        };
        ui.painter().rect(
            rect,
            CornerRadius::same(5),
            fill,
            outline,
            egui::StrokeKind::Inside,
        );
        let side = 27.0;
        let square = egui::Rect::from_min_size(
            egui::pos2(rect.center().x - side / 2.0, rect.top() + 4.0),
            Vec2::splat(side),
        );
        paint_icon(ui.painter(), square, self.icon, ink);
        let at = egui::pos2(
            rect.center().x - words.size().x / 2.0,
            rect.bottom() - words.size().y - 2.0,
        );
        ui.painter().galley(at, words, text);
        let label = self.words;
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, label));
        response
    }
}

/// A small tool whose drawing has a colour.
pub fn tinted_tool(
    ui: &mut Ui,
    icon: Icon,
    words: &str,
    tint: Tint,
    on: bool,
    enabled: bool,
) -> bool {
    let colour = tint.colour(ui.visuals());
    ui.scope(|ui| {
        ui.visuals_mut().widgets.inactive.fg_stroke.color = colour;
        tool_button(ui, icon, words, on, enabled)
    })
    .inner
}

/// A group of big buttons and small rows: `add` places them side by side and the caption goes under them. The group goes to the next row of the ribbon as a whole,
/// `width` being what it needs.
pub fn tall_group(ui: &mut Ui, caption: &str, width: f32, add: impl FnOnce(&mut Ui)) {
    let words = ui.painter().layout_no_wrap(
        caption.to_string(),
        egui::FontId::proportional(SMALL),
        ui.visuals().weak_text_color(),
    );
    let size = Vec2::new(width.max(words.size().x), TALL_HEIGHT + SMALL + 5.0);
    ui.allocate_ui_with_layout(size, Layout::top_down(egui::Align::Min), |ui| {
        ui.set_min_size(size);
        ui.spacing_mut().item_spacing = Vec2::new(GAP, 1.0);
        ui.allocate_ui_with_layout(
            Vec2::new(size.x, TALL_HEIGHT),
            Layout::left_to_right(egui::Align::Min),
            |ui| {
                ui.set_min_height(TALL_HEIGHT);
                add(ui);
            },
        );
        ui.vertical_centered(|ui| {
            ui.label(RichText::new(caption).small().weak());
        });
    });
    let (rect, _) = ui.allocate_exact_size(Vec2::new(7.0, size.y), Sense::hover());
    ui.painter().vline(
        rect.center().x,
        rect.shrink(4.0).y_range(),
        ui.visuals().widgets.noninteractive.bg_stroke,
    );
}

/// The height of what a [`tall_group`] holds: two rows of small tools.
pub const TALL_HEIGHT: f32 = 2.0 * TOOL + GAP;

/// Two rows of small tools beside big buttons.
pub fn two_rows(ui: &mut Ui, top: impl FnOnce(&mut Ui), bottom: impl FnOnce(&mut Ui)) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(GAP, GAP);
        ui.horizontal(top);
        ui.horizontal(bottom);
    });
}

/// The number and the unit of a text such as `15 mm`, `-2.5` or `30deg`; a formula or a name gives nothing.
pub fn split_unit(text: &str) -> Option<(f64, &str)> {
    let text = text.trim();
    let end = text
        .char_indices()
        .find(|(i, c)| {
            !(c.is_ascii_digit() || *c == '.' || *c == ',' || (matches!(c, '-' | '+') && *i == 0))
        })
        .map_or(text.len(), |(i, _)| i);
    // a decimal comma is read as a point
    let value = text.get(..end)?.replace(',', ".").parse::<f64>().ok()?;
    let unit = text.get(end..)?.trim();
    unit.chars()
        .all(|c| c.is_alphabetic() || c == '%')
        .then_some((value, unit))
}

/// A text as a number with its unit after it, in the shortest form with at most `decimals` decimals.
pub fn join_unit(value: f64, unit: &str, decimals: usize) -> String {
    let mut number = format!("{value:.decimals$}");
    if number.contains('.') {
        number = number
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_string();
    }
    if unit.is_empty() {
        number
    } else {
        format!("{number} {unit}")
    }
}

/// The decimals a dragged number is written with: the ones that were typed, and never less than three.
fn decimals_of(text: &str) -> usize {
    text.trim()
        .split_once(['.', ','])
        .map_or(0, |(_, rest)| {
            rest.chars().take_while(char::is_ascii_digit).count()
        })
        .clamp(3, 9)
}

/// A field for a quantity: it is typed freely (formulas too) and, when it holds a plain number, dragging the mark beside it changes it. The unit of the text is
/// kept; `unit` is what an empty field gets. The answer is whether the text changed.
pub fn unit_field(ui: &mut Ui, text: &mut String, unit: &str, step: f64, width: f32) -> bool {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 3.0;
        let edit = egui::TextEdit::singleline(text)
            .hint_text(unit)
            .desired_width(width);
        let mut changed = ui.add(edit).changed();
        let parsed = if text.trim().is_empty() {
            Some((0.0, unit.to_string()))
        } else {
            split_unit(text).map(|(v, u)| (v, u.to_string()))
        };
        if let Some((mut value, own)) = parsed {
            let drag = egui::DragValue::new(&mut value)
                .speed(step)
                .custom_formatter(|_, _| "\u{2195}".to_string());
            if ui.add(drag).changed() {
                *text = join_unit(value, &own, decimals_of(text));
                changed = true;
            }
        }
        changed
    })
    .inner
}

/// A slider with the unit after its number.
pub fn slider(
    ui: &mut Ui,
    value: &mut f64,
    range: std::ops::RangeInclusive<f64>,
    unit: &str,
) -> bool {
    let suffix = if unit.is_empty() {
        String::new()
    } else {
        format!(" {unit}")
    };
    // a value out of the range is left as it is until the person moves the slider
    ui.add(
        egui::Slider::new(value, range)
            .clamping(egui::SliderClamping::Edits)
            .suffix(suffix),
    )
    .changed()
}

/// A list to choose one of `values` from, shown with their `names`. `open` keeps it unfolded (for a picture of the window). The answer is whether it changed.
pub fn combo(
    ui: &mut Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    value: &mut String,
    values: &[&str],
    names: &[&str],
    width: f32,
) -> bool {
    let name_of = |v: &str| {
        values
            .iter()
            .position(|x| *x == v)
            .and_then(|i| names.get(i).copied())
            .map_or_else(|| v.to_string(), str::to_string)
    };
    let mut changed = false;
    egui::ComboBox::from_id_salt(id)
        .width(width)
        .selected_text(name_of(value))
        .show_ui(ui, |ui| {
            for v in values {
                if ui.selectable_label(value == v, name_of(v)).clicked() {
                    *value = (*v).to_string();
                    changed = true;
                }
            }
        });
    changed
}

/// A tool of a function that does not exist yet: drawn off, and the pointer over it says so in the language given by `words` and `not_yet`.
pub fn unavailable_tool(ui: &mut Ui, icon: Icon, words: &str, not_yet: &str) {
    tool_button(ui, icon, &format!("{words}: {not_yet}"), false, false);
}

/// A tool that opens a list under it; `add` fills the list.
pub fn tool_menu(ui: &mut Ui, icon: Icon, words: &str, enabled: bool, add: impl FnOnce(&mut Ui)) {
    tool_menu_held(ui, icon, words, enabled, false, add);
}

/// [`tool_menu`] that `held` keeps unfolded, for a picture of the window.
pub fn tool_menu_held(
    ui: &mut Ui,
    icon: Icon,
    words: &str,
    enabled: bool,
    held: bool,
    add: impl FnOnce(&mut Ui),
) {
    let enabled = enabled && ui.is_enabled();
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(Vec2::new(TOOL, TOOL), sense);
    let v = ui.visuals();
    let ink = if enabled {
        v.widgets.inactive.fg_stroke.color
    } else {
        v.weak_text_color().gamma_multiply(0.6)
    };
    if enabled && response.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(4), v.widgets.hovered.bg_fill);
    }
    let square =
        egui::Rect::from_center_size(rect.center() - Vec2::new(3.0, 0.0), Vec2::splat(ICON));
    paint_icon(ui.painter(), square, icon, ink);
    // the mark of a list at the lower right corner
    let tip = rect.right_bottom() - Vec2::new(5.0, 7.0);
    ui.painter().add(egui::Shape::convex_polygon(
        vec![
            tip + Vec2::new(-4.0, -2.0),
            tip + Vec2::new(3.0, -2.0),
            tip + Vec2::new(-0.5, 2.5),
        ],
        ink,
        Stroke::NONE,
    ));
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, words));
    let response = response.on_hover_text(words);
    if enabled {
        let popup = egui::Popup::menu(&response);
        if held {
            popup.open(true).show(add);
        } else {
            popup.show(add);
        }
    }
}

/// A switch with its words: on is filled with the colour of the program. The answer says that it changed.
pub fn toggle(ui: &mut Ui, on: &mut bool, words: &str) -> Response {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let (rect, mut response) = ui.allocate_exact_size(Vec2::new(28.0, 16.0), Sense::click());
        let label = ui.add(egui::Label::new(words).sense(Sense::click()));
        if response.clicked() || label.clicked() {
            *on = !*on;
            response.mark_changed();
        }
        let v = ui.visuals();
        let (track, knob) = if *on {
            (v.selection.bg_fill, v.selection.stroke.color)
        } else {
            (v.widgets.inactive.bg_fill, v.weak_text_color())
        };
        ui.painter().rect(
            rect,
            CornerRadius::same(8),
            track,
            v.widgets.inactive.bg_stroke,
            egui::StrokeKind::Inside,
        );
        let x = if *on {
            rect.right() - 8.0
        } else {
            rect.left() + 8.0
        };
        ui.painter()
            .circle_filled(egui::pos2(x, rect.center().y), 5.0, knob);
        let enabled = ui.is_enabled();
        response
            .widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, enabled, *on, words));
        response
    })
    .inner
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::about::Phoenix;
    use crate::tokens::ThemeMode;

    #[test]
    fn the_compact_controls_draw_and_nothing_acts_by_itself() {
        let ctx = egui::Context::default();
        crate::style::apply(&ctx, Phoenix::Cad, ThemeMode::Dark);
        let mut on = false;
        let mut changed = false;
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            ribbon(ui, "ribbon", |ui| {
                group(ui, "Files", 3, |ui| {
                    tool_button(ui, Icon::Save, "Save", false, true);
                    tool_menu(ui, Icon::Export, "Export", true, |ui| {
                        ui.label("STL");
                    });
                    unavailable_tool(ui, Icon::Fillet, "Fillet", NOT_AVAILABLE.0[0]);
                });
            });
            changed = toggle(ui, &mut on, "Snap").changed();
        });
        out.textures_delta.clear();
        assert!(!on && !changed);
    }

    #[test]
    fn the_big_buttons_and_the_fields_draw_and_nothing_acts_by_itself() {
        let ctx = egui::Context::default();
        crate::style::apply(&ctx, Phoenix::Cad, ThemeMode::Light);
        let mut text = "15 mm".to_string();
        let mut choice = "b".to_string();
        let mut number = 2.0;
        let mut clicked = false;
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            tall_group(ui, "Files", 120.0, |ui| {
                let mut main = Big::new(Icon::Save, "Save", Tint::Amber);
                main.primary = true;
                clicked = main.show(ui).clicked();
                two_rows(
                    ui,
                    |ui| {
                        for tint in Tint::ALL {
                            clicked |= tinted_tool(ui, Icon::Fit, "Fit", tint, false, true);
                        }
                    },
                    |ui| tool_menu_held(ui, Icon::Export, "Export", true, true, |_| {}),
                );
            });
            clicked |= unit_field(ui, &mut text, "mm", 0.1, 60.0);
            clicked |= slider(ui, &mut number, 0.0..=10.0, "%");
            clicked |= combo(ui, "c", &mut choice, &["a", "b"], &["A", "B"], 60.0);
        });
        out.textures_delta.clear();
        assert!(!clicked);
        assert_eq!((text.as_str(), choice.as_str()), ("15 mm", "b"));
    }

    #[test]
    fn a_quantity_is_split_from_its_unit_and_a_formula_is_left_alone() {
        assert_eq!(split_unit("15 mm"), Some((15.0, "mm")));
        assert_eq!(split_unit("-2.5"), Some((-2.5, "")));
        assert_eq!(split_unit("30deg"), Some((30.0, "deg")));
        assert_eq!(split_unit("2 * wall"), None);
        assert_eq!(split_unit("length"), None);
        assert_eq!(join_unit(15.5, "mm", 3), "15.5 mm");
        assert_eq!(join_unit(100.0, "", 0), "100");
    }

    #[test]
    fn a_group_is_as_wide_as_its_tools_or_its_words_and_the_notice_has_eight_languages() {
        assert_eq!(group_width(0, 0.0), TOOL);
        assert_eq!(group_width(3, 0.0), 3.0 * TOOL + 2.0 * GAP);
        assert_eq!(group_width(1, 200.0), 200.0);
        assert!(NOT_AVAILABLE.0.iter().all(|words| !words.is_empty()));
    }
}

#[cfg(test)]
mod quantity_tests {
    use super::*;

    #[test]
    fn a_decimal_comma_and_a_plus_sign_are_a_number() {
        assert_eq!(split_unit("2,5 mm"), Some((2.5, "mm")));
        assert_eq!(split_unit("+3"), Some((3.0, "")));
        assert_eq!((decimals_of("0.00005 mm"), decimals_of("15")), (5, 3));
    }

    #[test]
    fn drawing_a_slider_does_not_change_a_value_out_of_its_range() {
        let ctx = egui::Context::default();
        let mut value = 15.0;
        for _ in 0..2 {
            let out = ctx.run_ui(egui::RawInput::default(), |ui| {
                slider(ui, &mut value, 0.0..=10.0, "");
            });
            out.drop_without_applying_deltas();
        }
        assert_eq!(value, 15.0);
    }
}

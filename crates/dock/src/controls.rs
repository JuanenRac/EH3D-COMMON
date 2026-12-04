//! The compact controls of a professional window, drawn with egui over the look of [`crate::style`]: a ribbon of captioned groups of
//! tools, tools that open a list, a switch, and the way a function that does not exist yet is shown (visible, off and saying so, never a
//! control that seems to work and does nothing).

use crate::icons::Icon;
use crate::style::{paint_icon, tool_button};
use crate::tokens::{ICON, SMALL, TOOL};
use egui::{CornerRadius, Layout, Response, RichText, Sense, Stroke, Ui, Vec2};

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

/// A tool of a function that does not exist yet: drawn off, and the pointer over it says so in the language given by `words` and `not_yet`.
pub fn unavailable_tool(ui: &mut Ui, icon: Icon, words: &str, not_yet: &str) {
    tool_button(ui, icon, &format!("{words}: {not_yet}"), false, false);
}

/// A tool that opens a list under it; `add` fills the list.
pub fn tool_menu(ui: &mut Ui, icon: Icon, words: &str, enabled: bool, add: impl FnOnce(&mut Ui)) {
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
        egui::Popup::menu(&response).show(add);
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
    fn a_group_is_as_wide_as_its_tools_or_its_words_and_the_notice_has_eight_languages() {
        assert_eq!(group_width(0, 0.0), TOOL);
        assert_eq!(group_width(3, 0.0), 3.0 * TOOL + 2.0 * GAP);
        assert_eq!(group_width(1, 200.0), 200.0);
        assert!(NOT_AVAILABLE.0.iter().all(|words| !words.is_empty()));
    }
}

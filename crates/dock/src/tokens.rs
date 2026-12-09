// =============================================================================
// EH3D-COMMON - crates/dock/src/tokens.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The measures and the grounds of the look the programs share, dark and light, as data and without a window, so that every colour that text is
//! written on is checked by the tests. The colour of each program is not here: it goes on the accents (see [`crate::palette`]).

use crate::palette::Rgb;
use crate::texts::Text8;

/// The two looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ThemeMode {
    /// Cool graphite grounds with light text.
    #[default]
    Dark,
    /// Light grounds with dark text.
    Light,
}

impl ThemeMode {
    /// Both looks.
    pub const ALL: [ThemeMode; 2] = [ThemeMode::Dark, ThemeMode::Light];

    /// The word of a settings file.
    pub fn name(self) -> &'static str {
        match self {
            ThemeMode::Dark => "dark",
            ThemeMode::Light => "light",
        }
    }

    /// The look a settings file names, if it names one.
    pub fn from_name(text: &str) -> Option<ThemeMode> {
        let t = text.trim().to_ascii_lowercase();
        ThemeMode::ALL.into_iter().find(|m| m.name() == t)
    }

    /// The other look.
    pub fn toggled(self) -> ThemeMode {
        match self {
            ThemeMode::Dark => ThemeMode::Light,
            ThemeMode::Light => ThemeMode::Dark,
        }
    }

    /// What a menu calls the look, in eight languages.
    pub fn label(self) -> Text8 {
        match self {
            ThemeMode::Dark => Text8([
                "Dark theme",
                "Tema oscuro",
                "Tema scuro",
                "Dunkles Design",
                "Thème sombre",
                "Tema escuro",
                "深色主题",
                "ダークテーマ",
            ]),
            ThemeMode::Light => Text8([
                "Light theme",
                "Tema claro",
                "Tema chiaro",
                "Helles Design",
                "Thème clair",
                "Tema claro",
                "浅色主题",
                "ライトテーマ",
            ]),
        }
    }

    /// The colours of the look.
    pub const fn tokens(self) -> Tokens {
        match self {
            ThemeMode::Dark => Tokens {
                chrome: [0x17, 0x18, 0x1b],
                panel: [0x1e, 0x20, 0x24],
                window: [0x25, 0x27, 0x2c],
                field: [0x13, 0x14, 0x17],
                control: [0x2c, 0x2f, 0x35],
                hover: [0x36, 0x3a, 0x41],
                pressed: [0x41, 0x45, 0x4e],
                border: [0x3a, 0x3e, 0x46],
                stripe: [0x23, 0x25, 0x2a],
                text: [0xe4, 0xe6, 0xea],
                dim: [0x9e, 0xa4, 0xae],
                good: [0x6f, 0xcf, 0x7a],
                warn: [0xf2, 0xb5, 0x44],
                bad: [0xff, 0x7a, 0x7a],
            },
            ThemeMode::Light => Tokens {
                chrome: [0xe9, 0xeb, 0xef],
                panel: [0xf7, 0xf8, 0xfa],
                window: [0xff, 0xff, 0xff],
                field: [0xff, 0xff, 0xff],
                control: [0xec, 0xee, 0xf2],
                hover: [0xe0, 0xe3, 0xe9],
                pressed: [0xd3, 0xd7, 0xdf],
                border: [0xc9, 0xcd, 0xd6],
                stripe: [0xee, 0xf0, 0xf4],
                text: [0x1d, 0x20, 0x26],
                dim: [0x50, 0x57, 0x62],
                good: [0x17, 0x6a, 0x2c],
                warn: [0x7c, 0x50, 0x00],
                bad: [0xa8, 0x1f, 0x19],
            },
        }
    }
}

/// The grounds and the inks of a look.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tokens {
    /// Menu bar, tool bar, status bar and the bars of the tabs.
    pub chrome: Rgb,
    /// The ground of the panels.
    pub panel: Rgb,
    /// Dialogs, menus and floating windows.
    pub window: Rgb,
    /// Boxes to type in.
    pub field: Rgb,
    /// A button at rest.
    pub control: Rgb,
    /// A button under the pointer.
    pub hover: Rgb,
    /// A button held down or a list that is open.
    pub pressed: Rgb,
    /// Outlines and dividers.
    pub border: Rgb,
    /// Every other row of a table.
    pub stripe: Rgb,
    /// Text.
    pub text: Rgb,
    /// Text that matters less.
    pub dim: Rgb,
    /// All is well.
    pub good: Rgb,
    /// Attention.
    pub warn: Rgb,
    /// Something is wrong.
    pub bad: Rgb,
}

/// Size of the small text, in points.
pub const SMALL: f32 = 11.5;
/// Size of the text of the panels and of the buttons.
pub const BODY: f32 = 13.5;
/// Size of a heading.
pub const HEADING: f32 = 17.0;
/// Size of the fixed-width text.
pub const MONO: f32 = 12.5;
/// The side of the drawing of a tool.
pub const ICON: f32 = 18.0;
/// The height of a button of a tool bar.
pub const TOOL: f32 = 30.0;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::palette::{contrast, TEXT_CONTRAST};

    #[test]
    fn every_ink_reads_on_every_ground_of_its_look() {
        for mode in ThemeMode::ALL {
            let t = mode.tokens();
            for ground in [t.chrome, t.panel, t.window, t.field, t.stripe] {
                for ink in [t.text, t.dim, t.good, t.warn, t.bad] {
                    assert!(
                        contrast(ink, ground) >= TEXT_CONTRAST,
                        "{mode:?} {ink:?} on {ground:?}"
                    );
                }
            }
            for ground in [t.control, t.hover, t.pressed] {
                assert!(contrast(t.text, ground) >= TEXT_CONTRAST, "{mode:?}");
            }
        }
    }

    #[test]
    fn a_look_is_read_by_name_toggles_and_has_a_word_in_every_language() {
        assert_eq!(ThemeMode::default(), ThemeMode::Dark);
        for mode in ThemeMode::ALL {
            assert_eq!(ThemeMode::from_name(mode.name()), Some(mode));
            assert_eq!(mode.toggled().toggled(), mode);
            assert!(mode.label().0.iter().all(|w| !w.is_empty()));
        }
        assert_eq!(ThemeMode::from_name(" LIGHT "), Some(ThemeMode::Light));
        assert_eq!(ThemeMode::from_name("sepia"), None);
    }
}

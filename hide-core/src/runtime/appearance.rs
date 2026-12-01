//! Settings › Appearance: the one place its fields are written, by each
//! control's event and by a copy of another machine's Appearance alike, so
//! a check or a side effect added to a field reaches both.

use super::Runtime;
use crate::model::{ColorTheme, ThemePreference};

/// The Appearance fields one write sets; a field left `None` keeps its value.
#[derive(Default)]
pub(super) struct AppearanceSet {
    pub(super) color_theme: Option<ColorTheme>,
    pub(super) theme: Option<ThemePreference>,
    pub(super) accent_hex: Option<String>,
    pub(super) font_size: Option<f32>,
    pub(super) terminal_font_size: Option<f32>,
    pub(super) terminal_font_family: Option<String>,
    pub(super) rail_counts_shown: Option<bool>,
}

impl Runtime {
    /// Writes each given field. A value its control could not have sent
    /// (an accent that is not `#` and six hex digits, a size outside its
    /// slider, a font name the field refuses) keeps the last one and is
    /// logged, never shown. Says whether any field moved; the caller saves.
    pub(super) fn set_appearance(&mut self, set: AppearanceSet) -> bool {
        let AppearanceSet {
            color_theme,
            theme,
            accent_hex,
            font_size,
            terminal_font_size,
            terminal_font_family,
            rail_counts_shown,
        } = set;
        let accent_hex = accent_hex.filter(|hex| {
            crate::model::accent_hex_fits(hex) || {
                self.push_diagnostic(
                    "ui_state.accent_invalid",
                    format!(
                        "An accent of {} characters is not # and six hex digits; kept the last one",
                        hex.chars().count()
                    ),
                );
                false
            }
        });
        let font_size = font_size.filter(|&size| {
            crate::model::font_size_fits(size) || {
                self.push_diagnostic(
                    "ui_state.font_size_out_of_range",
                    format!(
                        "Interface text size {size} is outside {}..={}; kept the last one",
                        crate::model::FONT_SIZE_MIN,
                        crate::model::FONT_SIZE_MAX
                    ),
                );
                false
            }
        });
        let terminal_font_size = terminal_font_size.filter(|&size| {
            crate::model::terminal_font_size_fits(size) || {
                self.push_diagnostic(
                    "ui_state.terminal_font_size_out_of_range",
                    format!(
                        "Terminal font size {size} is outside {}..={}; kept the last one",
                        crate::model::TERMINAL_FONT_SIZE_MIN,
                        crate::model::TERMINAL_FONT_SIZE_MAX
                    ),
                );
                false
            }
        });
        let terminal_font_family = terminal_font_family.filter(|family| {
            crate::model::terminal_font_family_fits(family) || {
                self.push_diagnostic(
                    "ui_state.terminal_font_family_invalid",
                    format!(
                        "A terminal font name of {} characters is not trimmed, longer than {} or holds a control character; kept the last one",
                        family.chars().count(),
                        crate::model::TERMINAL_FONT_FAMILY_MAX_CHARS
                    ),
                );
                false
            }
        });
        let ui = &mut self.snapshot.ui_state;
        let mut moved = false;
        fn put<T: PartialEq>(field: &mut T, value: Option<T>, moved: &mut bool) {
            if let Some(value) = value
                && *field != value
            {
                *field = value;
                *moved = true;
            }
        }
        put(&mut ui.color_theme, color_theme, &mut moved);
        put(&mut ui.theme, theme, &mut moved);
        put(&mut ui.accent_hex, accent_hex, &mut moved);
        put(&mut ui.font_size, font_size, &mut moved);
        put(&mut ui.terminal_font_size, terminal_font_size, &mut moved);
        put(
            &mut ui.terminal_font_family,
            terminal_font_family,
            &mut moved,
        );
        put(&mut ui.rail_counts_shown, rail_counts_shown, &mut moved);
        moved
    }

    /// One Appearance control's event: the field it sets, saved when it moved.
    pub(super) fn set_appearance_saved(&mut self, set: AppearanceSet) -> bool {
        let moved = self.set_appearance(set);
        if moved {
            self.persist_ui_state();
        }
        moved
    }
}

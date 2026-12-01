//! Separate surfaces: window background, individual tabs, and floating panels.
use std::path::{MAIN_SEPARATOR, Path};

pub const WINDOW_BACKGROUND: u32 = 0x0e1014;
pub const PANEL_BACKGROUND: u32 = 0x191d24;
pub const PANEL_OPACITY: f32 = 0.3;
pub const TAB_BACKGROUND: u32 = PANEL_BACKGROUND;
pub const TAB_OPACITY: f32 = PANEL_OPACITY;
pub const TAB_SELECTED_BACKGROUND: u32 = 0x425c64;
pub const TAB_SELECTED_OPACITY: f32 = 0.8;
pub const TAB_SELECTED_FOREGROUND: u32 = 0xe8edf0;
pub const TAB_UNDERLINE_COLOR: u32 = 0x8ca7b4;
pub const SELECTION_BACKGROUND: u32 = 0xe0e3e9;
pub const SELECTION_FOREGROUND: u32 = 0x191d24;
pub const PANEL_GAP: f32 = 10.;
pub const PANEL_RADIUS: f32 = 12.;
pub const PANEL_SCROLLBAR_RIGHT_INSET: f32 = 4.;
pub const PANEL_SCROLLBAR_RADIUS: f32 = 4.;
pub const PANEL_TOP_GAP: f32 = 0.;
pub const TAB_VERTICAL_PADDING: f32 = 4.;
/// A thin glyph shadow, independent of foreground and background opacity.
pub const TAB_TEXT_SHADOW_OPACITY: f32 = 0.7;
pub const TAB_TEXT_SHADOW_OFFSET_Y: f32 = 1.;
pub const TITLE_BAR_DRAG_GAP: f32 = 20.;
pub const NEW_TAB_BUTTON_GAP: f32 = 20.;
pub const NEW_TAB_ICON_SIZE: f32 = 16.;
pub const TAB_DIRECTORY_SIDE_GAP: f32 = 8.;
pub const TAB_DIRECTORY_MIN_WIDTH: f32 = 64.;
pub const TAB_DIRECTORY_MAX_WIDTH: f32 = 128.;
/// Comfortable whole-tab width; crowded tabs shrink to their content minimum.
pub const TAB_PREFERRED_WIDTH: f32 = 260.;
// Standard AppKit traffic-light button frame height (not its painted circle).
pub const TRAFFIC_LIGHT_HEIGHT: f32 = 14.;
// Three 14px frames at x=12 with the standard 6px spacing end at x=66.
pub const TRAFFIC_LIGHTS_RIGHT: f32 = 66.;

pub fn tab_height(font_size: f32) -> f32 {
    if font_size <= 16. { 26. } else { 30. }
}

pub fn title_bar_height(font_size: f32) -> f32 {
    tab_height(font_size).max((font_size * 1.25).ceil()) + TAB_VERTICAL_PADDING * 2.
}

pub fn traffic_light_y(font_size: f32) -> f32 {
    (title_bar_height(font_size) - TRAFFIC_LIGHT_HEIGHT) / 2.
}

pub fn tab_directory(cwd: &str) -> &str {
    let trimmed = cwd.trim_end_matches(['/', '\\']);
    if trimmed.is_empty() || trimmed.ends_with(':') {
        return cwd;
    }
    trimmed.rsplit(['/', '\\']).next().unwrap_or(cwd)
}

/// Abbreviate only a complete home path prefix, never a similarly named directory.
pub fn abbreviate_home(cwd: &str, home: Option<&Path>) -> String {
    let Some(home) = home.filter(|home| !home.as_os_str().is_empty()) else {
        return cwd.to_owned();
    };
    let Ok(relative) = Path::new(cwd).strip_prefix(home) else {
        return cwd.to_owned();
    };
    if relative.as_os_str().is_empty() {
        "~".into()
    } else {
        format!("~{MAIN_SEPARATOR}{}", relative.to_string_lossy())
    }
}

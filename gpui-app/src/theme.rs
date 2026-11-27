//! AudioSlim's macOS palette (system blue accent, Apple grays) as GPUI Kit
//! light and dark themes. Keys left out fall back to GPUI Kit's defaults.

use gpui_kit::App;
use gpui_kit::component::{Theme, ThemeRegistry};

const THEMES: &str = include_str!("theme.json");

/// Registers the AudioSlim themes as the light and dark themes. Call after
/// `gpui_kit::init` and before the first `Theme::change`.
pub fn install(cx: &mut App) {
    let registry = ThemeRegistry::global_mut(cx);
    registry
        .load_themes_from_str(THEMES)
        .expect("bundled theme.json is valid");
    let light = registry.themes()["AudioSlim Light"].clone();
    let dark = registry.themes()["AudioSlim Dark"].clone();

    Theme::update(cx, |theme| {
        theme.light_theme = light;
        theme.dark_theme = dark;
    });
}

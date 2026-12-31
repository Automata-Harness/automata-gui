// SPDX-License-Identifier: MIT OR Apache-2.0
//! GUI palette and widget primitives resolved from shared replen-ui tokens.

use eframe::egui::{self, Color32, Stroke};
use replen_ui::tokens::{
    self, AnsiColour, ButtonVariant, MotionPreference, MotionSpeed, SemanticCellKind, StatusTone,
    TokenSnapshot, motion_duration_ms,
};
use replen_ui::{Theme, ThemeCatalog};
use serde_json::Value;

/// Resolve one bundled theme by name, falling back to the Ayu Dark default.
#[must_use]
pub fn theme_from_name(name: &str) -> Theme {
    let catalog = ThemeCatalog::bundled();
    catalog
        .get(name)
        .or_else(|_| catalog.get(catalog.default_name()))
        .map_or_else(|_| default_theme(), Clone::clone)
}

/// Resolve the snapshot theme, falling back to the bundled Ayu Dark default.
#[must_use]
pub fn theme_from_snapshot(snapshot: &Value) -> Theme {
    let name = snapshot
        .get("theme")
        .and_then(Value::as_str)
        .unwrap_or("ayu-dark");
    theme_from_name(name)
}

/// Derive the Pulse palette from the paired signal theme.
#[must_use]
pub fn pulse_theme(theme: &Theme) -> Theme {
    if theme.name != "signal" && theme.name != "pulse" {
        return theme.clone();
    }
    let mut pulse = theme.clone();
    pulse.name = String::from("pulse");
    pulse.label = String::from("Pulse");
    pulse.description =
        String::from("Black chassis, cyan accent and magenta pulse on the signal base");
    pulse.dark = true;
    pulse.tokens.bg = String::from("#020203");
    pulse.tokens.surface = String::from("#09090b");
    pulse.tokens.surface_raised = String::from("#101013");
    pulse.tokens.text = String::from("#ededef");
    pulse.tokens.muted = String::from("#a0a0a8");
    pulse.tokens.faint = String::from("#6c6c74");
    pulse.tokens.accent = String::from("#5ad8e6");
    pulse.tokens.success = String::from("#3ecf8e");
    pulse.tokens.warning = String::from("#f5a524");
    pulse.tokens.danger = String::from("#ff6166");
    pulse.tokens.border = String::from("#1c1d23");
    pulse.tokens.diff_add = String::from("#3ecf8e");
    pulse.tokens.diff_remove = String::from("#ff6166");
    pulse.tokens.selection = String::from("#242031");
    pulse.tokens.focus = String::from("#5ad8e6");
    pulse.tokens.link = String::from("#f068c8");
    pulse.syntax = replen_ui::SyntaxTokens::from_tokens(&pulse.tokens);
    pulse.syntax_styles.clear();
    pulse
}

/// Bundled default theme (Ayu Dark).
#[must_use]
pub fn default_theme() -> Theme {
    let catalog = ThemeCatalog::bundled();
    catalog
        .get(catalog.default_name())
        .cloned()
        .unwrap_or_else(|_| catalog.themes()[0].clone())
}

fn hex_colour(value: &str) -> Color32 {
    let value = value.trim_start_matches('#');
    if value.len() != 6 || !value.is_ascii() {
        return Color32::from_rgb(255, 255, 255);
    }
    let byte = |index: usize| u8::from_str_radix(&value[index..index + 2], 16).unwrap_or(255);
    Color32::from_rgb(byte(0), byte(2), byte(4))
}

/// Resolve one semantic role to an egui colour.
#[must_use]
pub fn colour(theme: &Theme, role: &str) -> Color32 {
    hex_colour(theme.tokens.role(role).unwrap_or(&theme.tokens.text))
}

/// Build a syntax-highlighted egui layout job from shared AST syntax roles.
#[must_use]
pub fn highlight_layout(
    theme: &Theme,
    source: &str,
    language: &str,
    size: f32,
) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    let lines = replen_ui::highlight_syntax(source, language);
    for (line_index, line) in lines.iter().enumerate() {
        if line_index > 0 {
            job.append("\n", 0.0, egui::TextFormat::default());
        }
        for span in line {
            let style = theme.syntax_style(&span.role);
            let mut format = egui::TextFormat {
                font_id: egui::FontId::monospace(size),
                color: hex_colour(&style.fg),
                italics: style.italic,
                underline: egui::Stroke::new(1.0, hex_colour(&style.fg)),
                ..egui::TextFormat::default()
            };
            if !style.underline {
                format.underline = egui::Stroke::NONE;
            }
            if let Some(bg) = &style.bg {
                format.background = hex_colour(bg);
            }
            if style.reverse {
                let fg = hex_colour(&style.fg);
                format.background = fg;
                format.color = colour(theme, "bg");
            }
            job.append(&span.text, 0.0, format);
        }
    }
    job
}

/// Build egui visuals from the shared theme tokens.
#[must_use]
pub fn visuals(theme: &Theme) -> egui::Visuals {
    let mut visuals = if theme.dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    visuals.panel_fill = colour(theme, "bg");
    visuals.window_fill = colour(theme, "surface-raised");
    visuals.extreme_bg_color = colour(theme, "surface");
    visuals.faint_bg_color = colour(theme, "surface");
    visuals.override_text_color = Some(colour(theme, "text"));
    visuals.widgets.noninteractive.fg_stroke.color = colour(theme, "muted");
    visuals.widgets.noninteractive.bg_stroke.color = colour(theme, "border");
    visuals.widgets.inactive.bg_fill = colour(theme, "surface");
    visuals.widgets.inactive.weak_bg_fill = colour(theme, "surface");
    visuals.widgets.inactive.fg_stroke.color = colour(theme, "text");
    visuals.widgets.inactive.bg_stroke.color = colour(theme, "border");
    visuals.widgets.hovered.bg_fill = colour(theme, "selection");
    visuals.widgets.hovered.fg_stroke.color = colour(theme, "text");
    visuals.widgets.hovered.bg_stroke.color = colour(theme, "focus");
    visuals.widgets.active.bg_fill = colour(theme, "selection");
    visuals.widgets.active.fg_stroke.color = colour(theme, "text");
    visuals.widgets.active.bg_stroke.color = colour(theme, "focus");
    visuals.selection.bg_fill = colour(theme, "selection");
    visuals.hyperlink_color = colour(theme, "link");
    visuals.warn_fg_color = colour(theme, "warning");
    visuals.error_fg_color = colour(theme, "danger");
    visuals
}

/// Map a session status string to the shared status tone.
#[must_use]
pub fn status_tone(status: &str) -> StatusTone {
    match status {
        "streaming" | "running" => StatusTone::Running,
        "permission" | "warning" => StatusTone::Warning,
        "idle" => StatusTone::Idle,
        "stopped" | "error" | "terminated" => StatusTone::Error,
        "denied" => StatusTone::Denied,
        _ => StatusTone::Ok,
    }
}

/// Resolve a session status label and colour from the shared status tokens.
#[must_use]
pub fn status_label(theme: &Theme, status: &str) -> (&'static str, Color32) {
    let label = match status {
        "streaming" => "Streaming",
        "permission" => "Permission",
        "idle" => "Idle",
        "stopped" => "Stopped",
        "error" => "Error",
        _ => "Complete",
    };
    let resolved = tokens::status_style(theme, status_tone(status));
    (label, hex_colour(&resolved.colour))
}

/// Resolve one ANSI palette colour.
#[must_use]
pub fn ansi_colour(theme: &Theme, colour: AnsiColour) -> Color32 {
    hex_colour(&tokens::ansi_style(theme, colour).colour)
}

/// Resolve one ANSI palette colour by index 0..15.
#[must_use]
pub fn ansi_by_index(theme: &Theme, index: u8) -> Option<Color32> {
    AnsiColour::from_code(index).map(|colour| ansi_colour(theme, colour))
}

/// Resolve semantic cell text, accent and background colours.
#[must_use]
pub fn cell_colours(theme: &Theme, kind: SemanticCellKind) -> (Color32, Color32, Color32) {
    let style = tokens::semantic_cell_style(theme, kind);
    (
        hex_colour(&style.text_colour),
        hex_colour(&style.accent_colour),
        hex_colour(&style.background_colour),
    )
}

/// Resolved egui button palette.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ButtonPalette {
    pub bg: Color32,
    pub fg: Color32,
    pub border: Color32,
    pub focus: Color32,
    pub radius_px: u16,
    pub focus_ring_px: u16,
}

/// Resolve one button palette.
#[must_use]
pub fn button_palette(theme: &Theme, variant: ButtonVariant) -> ButtonPalette {
    let style = tokens::button_style(theme, variant);
    ButtonPalette {
        bg: hex_colour(&style.bg_colour),
        fg: hex_colour(&style.fg_colour),
        border: hex_colour(&style.border_colour),
        focus: hex_colour(&style.focus_colour),
        radius_px: style.radius_px,
        focus_ring_px: style.focus_ring_px,
    }
}

/// Resolved egui status badge palette.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BadgePalette {
    pub fg: Color32,
    pub bg: Color32,
    pub border: Color32,
}

/// Resolve one status badge palette.
#[must_use]
pub fn badge_palette(theme: &Theme, tone: StatusTone) -> BadgePalette {
    let style = tokens::badge_style(theme, tone);
    BadgePalette {
        fg: hex_colour(&style.fg_colour),
        bg: hex_colour(&style.bg_colour),
        border: hex_colour(&style.border_colour),
    }
}

/// Resolve the shared focus ring stroke.
#[must_use]
pub fn focus_stroke(theme: &Theme) -> Stroke {
    let ring = tokens::focus_ring(theme);
    Stroke::new(f32::from(ring.width_px), hex_colour(&ring.colour))
}

/// Motion preference applied to shared motion durations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MotionMode {
    /// Use the requested motion speed.
    Full,
    /// Collapse every animation to zero duration.
    Reduced,
}

/// Shared motion duration in milliseconds.
#[must_use]
pub const fn motion_ms(speed: MotionSpeed, mode: MotionMode) -> u16 {
    let preference = match mode {
        MotionMode::Full => MotionPreference::Full,
        MotionMode::Reduced => MotionPreference::Reduced,
    };
    motion_duration_ms(speed, preference)
}

/// Deterministic shared token snapshot for GUI parity tests.
#[must_use]
pub fn snapshot(theme: &Theme) -> TokenSnapshot {
    tokens::snapshot(theme)
}

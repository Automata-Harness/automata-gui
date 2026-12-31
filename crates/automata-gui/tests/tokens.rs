// SPDX-License-Identifier: MIT OR Apache-2.0

use automata_gui::tokens;
use automata_gui::tokens::MotionMode;
use automata_ui::ThemeCatalog;
use automata_ui::tokens::{
    AnsiColour, ButtonVariant, MotionSpeed, SemanticCellKind, StatusTone, TOKEN_ROLE_NAMES,
};
use eframe::egui::Color32;

fn expected(hex: &str) -> Color32 {
    let value = hex.trim_start_matches('#');
    let byte = |index: usize| u8::from_str_radix(&value[index..index + 2], 16).unwrap_or(255);
    Color32::from_rgb(byte(0), byte(2), byte(4))
}

#[test]
fn gui_visuals_match_shared_theme_roles() -> Result<(), Box<dyn std::error::Error>> {
    let catalog = ThemeCatalog::bundled();
    for name in ["ayu-dark", "ayu-light", "tokyo-night"] {
        let theme = catalog.get(name)?;
        let snap = tokens::snapshot(theme);
        for role in TOKEN_ROLE_NAMES {
            assert_eq!(
                tokens::colour(theme, role),
                expected(theme.tokens.role(role).ok_or("role")?),
                "{name} role {role}"
            );
            assert_eq!(
                snap.roles.get(role).map(String::as_str),
                theme.tokens.role(role)
            );
        }
        let visuals = tokens::visuals(theme);
        assert_eq!(visuals.panel_fill, tokens::colour(theme, "bg"));
        assert_eq!(visuals.window_fill, tokens::colour(theme, "surface-raised"));
        assert_eq!(visuals.extreme_bg_color, tokens::colour(theme, "surface"));
        assert_eq!(
            visuals.override_text_color,
            Some(tokens::colour(theme, "text"))
        );
        assert_eq!(visuals.hyperlink_color, tokens::colour(theme, "link"));
        assert_eq!(visuals.warn_fg_color, tokens::colour(theme, "warning"));
        assert_eq!(visuals.error_fg_color, tokens::colour(theme, "danger"));
        assert_eq!(
            visuals.widgets.inactive.bg_fill,
            tokens::colour(theme, "surface")
        );
        assert_eq!(
            visuals.widgets.inactive.bg_stroke.color,
            tokens::colour(theme, "border")
        );
        assert_eq!(
            visuals.widgets.hovered.bg_stroke.color,
            tokens::colour(theme, "focus")
        );
        assert_eq!(
            visuals.selection.bg_fill,
            tokens::colour(theme, "selection")
        );
        assert_eq!(visuals.dark_mode, theme.dark);
        assert_eq!(
            tokens::theme_from_snapshot(&serde_json::json!({"theme": name})).name,
            name
        );
    }
    assert_eq!(
        tokens::theme_from_snapshot(&serde_json::json!({"theme": "missing"})).name,
        "signal"
    );
    Ok(())
}

#[test]
fn gui_primitives_match_shared_token_snapshot() -> Result<(), Box<dyn std::error::Error>> {
    let catalog = ThemeCatalog::bundled();
    for name in ["ayu-dark", "ayu-light", "tokyo-night"] {
        let theme = catalog.get(name)?;
        let snap = tokens::snapshot(theme);
        for status in [
            "streaming",
            "permission",
            "idle",
            "stopped",
            "error",
            "complete",
        ] {
            let (label, colour) = tokens::status_label(theme, status);
            assert_ne!(label, "");
            let tone = tokens::status_tone(status);
            assert_eq!(
                colour,
                expected(&snap.statuses[tone.as_str()].colour),
                "{name} status {status}"
            );
        }
        for colour in AnsiColour::ALL {
            let resolved = tokens::ansi_colour(theme, colour);
            assert_eq!(resolved, expected(&snap.ansi[colour.as_str()].colour));
            assert_eq!(tokens::ansi_by_index(theme, colour.code()), Some(resolved));
        }
        assert_eq!(tokens::ansi_by_index(theme, 16), None);
        for kind in SemanticCellKind::ALL {
            let (text, accent, background) = tokens::cell_colours(theme, kind);
            let cell = &snap.cells[kind.as_str()];
            assert_eq!(text, expected(&cell.text_colour));
            assert_eq!(accent, expected(&cell.accent_colour));
            assert_eq!(background, expected(&cell.background_colour));
        }
        for variant in ButtonVariant::ALL {
            let palette = tokens::button_palette(theme, variant);
            let style = &snap.buttons[variant.as_str()];
            assert_eq!(palette.bg, expected(&style.bg_colour));
            assert_eq!(palette.fg, expected(&style.fg_colour));
            assert_eq!(palette.border, expected(&style.border_colour));
            assert_eq!(palette.focus, expected(&style.focus_colour));
            assert_eq!(palette.radius_px, 10);
            assert_eq!(palette.focus_ring_px, 2);
        }
        for tone in StatusTone::ALL {
            let badge = tokens::badge_palette(theme, tone);
            let style = &snap.badges[tone.as_str()];
            assert_eq!(badge.fg, expected(&style.fg_colour));
            assert_eq!(badge.bg, expected(&style.bg_colour));
            assert_eq!(badge.border, expected(&style.border_colour));
            assert_eq!(badge.fg, expected(&snap.statuses[tone.as_str()].colour));
        }
        let focus = tokens::focus_stroke(theme);
        assert_eq!(focus.width, 2.0);
        assert_eq!(focus.color, tokens::colour(theme, "focus"));
        assert_eq!(
            tokens::motion_ms(MotionSpeed::Normal, MotionMode::Full),
            160
        );
        assert_eq!(
            tokens::motion_ms(MotionSpeed::Normal, MotionMode::Reduced),
            0
        );
    }
    Ok(())
}

#[test]
fn pulse_theme_derives_black_chassis_and_cyan_magenta_accent()
-> Result<(), Box<dyn std::error::Error>> {
    let catalog = ThemeCatalog::bundled();
    let signal = catalog.get("signal")?;
    let pulse = tokens::pulse_theme(signal);
    assert_eq!(pulse.name, "pulse");
    assert_eq!(pulse.label, "Pulse");
    assert!(pulse.dark);
    assert_eq!(pulse.tokens.bg, "#020203");
    assert_eq!(pulse.tokens.surface, "#09090b");
    assert_eq!(pulse.tokens.accent, "#5ad8e6");
    assert_eq!(pulse.tokens.link, "#f068c8");
    assert_eq!(pulse.tokens.success, "#3ecf8e");
    assert!(pulse.tokens.validate().is_ok());
    assert_eq!(pulse.syntax.keyword, pulse.tokens.accent);
    assert_eq!(pulse.syntax.function, pulse.tokens.link);
    Ok(())
}

#[test]
fn ast_highlight_layout_uses_per_symbol_colours_and_highlights()
-> Result<(), Box<dyn std::error::Error>> {
    let catalog = ThemeCatalog::bundled();
    let theme = catalog.get("dracula")?;
    let job = tokens::highlight_layout(
        theme,
        "def build(x): return parse(x.y) + 1.5 if True else None",
        "python",
        12.0,
    );
    assert!(job.sections.len() > 5, "expected per-symbol sections");
    let mut colours = std::collections::BTreeSet::new();
    for section in &job.sections {
        colours.insert((
            section.format.color.to_array(),
            section.format.background.to_array(),
        ));
    }
    assert!(
        colours.len() >= 5,
        "symbols collapse to one style: {colours:?}"
    );
    assert!(
        job.sections
            .iter()
            .any(|section| section.format.background != eframe::egui::Color32::TRANSPARENT),
        "highlight background missing"
    );
    Ok(())
}

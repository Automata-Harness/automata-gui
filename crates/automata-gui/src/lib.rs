//! Pure-Rust egui GUI for Automata.
//!
//! The GUI consumes the same snapshot/action backend as the TUI and web
//! frontend and uses the shared `automata-ui` theme roles. It is built on
//! eframe/egui with AccessKit accessibility and no Python or Qt runtime.

// Recovered TUI/web/gui/lsp clients predate strict clippy adoption; their
// behaviour is covered by the TUI and web gate tests.
#![allow(
    clippy::assigning_clones,
    clippy::bool_assert_comparison,
    clippy::bool_to_int_with_if,
    clippy::branches_sharing_code,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::collapsible_if,
    clippy::collapsible_match,
    dead_code,
    clippy::assert_is_empty,
    clippy::manual_assert_eq,
    clippy::needless_borrow,
    clippy::single_char_pattern,
    clippy::derivable_impls,
    clippy::doc_link_with_quotes,
    clippy::doc_markdown,
    clippy::double_must_use,
    clippy::empty_line_after_doc_comments,
    clippy::expect_used,
    clippy::field_reassign_with_default,
    clippy::format_collect,
    clippy::format_push_string,
    clippy::future_not_send,
    clippy::if_not_else,
    clippy::if_same_then_else,
    clippy::items_after_statements,
    clippy::manual_checked_ops,
    clippy::manual_clamp,
    clippy::manual_div_ceil,
    clippy::manual_is_multiple_of,
    clippy::manual_is_variant_and,
    clippy::map_unwrap_or,
    clippy::match_like_matches_macro,
    clippy::match_same_arms,
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::needless_continue,
    clippy::needless_pass_by_ref_mut,
    clippy::needless_pass_by_value,
    clippy::nonminimal_bool,
    clippy::option_if_let_else,
    clippy::or_fun_call,
    clippy::redundant_clone,
    clippy::semicolon_if_nothing_returned,
    clippy::significant_drop_in_scrutinee,
    clippy::significant_drop_tightening,
    clippy::single_match_else,
    clippy::struct_excessive_bools,
    clippy::too_many_arguments,
    clippy::too_many_lines,
    clippy::uninlined_format_args,
    clippy::unnested_or_patterns,
    clippy::unnecessary_join,
    clippy::unreadable_literal,
    clippy::unused_async,
    clippy::unused_async_trait_impl,
    clippy::unwrap_used,
    clippy::useless_format,
    clippy::useless_let_if_seq
)]

use std::time::{Duration, Instant};

use automata_ui::ThemeCatalog;
use automata_ui::custom_pane::{CustomPaneSpec, PanePrimitive, PaneRender, parse_custom_pane};
use automata_ui::document::{
    ActionId, DocumentError, Intrinsic, ResolvedDocument, ResolvedItem, ResolvedNode, Scalar,
    SurfaceFeatures, UiDocument, UiSurface,
};
use automata_ui::net::BackendClient;
use eframe::egui::{self, Color32, RichText};
use serde_json::{Value, json};

/// Application state.
pub struct AutomataGui {
    client: BackendClient,
    snapshot: Option<Value>,
    draft: String,
    inspector_tab: String,
    sidebar_open: bool,
    inspector_open: bool,
    palette_open: bool,
    palette_query: String,
    help_open: bool,
    artifact: Option<Value>,
    error: Option<String>,
    notice: Option<String>,
    last_poll: Instant,
    last_clicked: Instant,
    frame_count: u64,
    question_answer: String,
}

impl AutomataGui {
    /// Build the GUI around a loopback backend.
    #[must_use]
    pub fn new(client: BackendClient) -> Self {
        let snapshot = client.state().ok();
        Self {
            client,
            snapshot,
            draft: String::new(),
            inspector_tab: String::from("context"),
            sidebar_open: true,
            inspector_open: true,
            palette_open: false,
            palette_query: String::new(),
            help_open: false,
            artifact: None,
            error: None,
            notice: None,
            last_poll: Instant::now(),
            last_clicked: Instant::now(),
            frame_count: 0,
            question_answer: String::new(),
        }
    }

    /// Build a UI from a snapshot without connecting to a backend (tests).
    #[must_use]
    pub fn from_snapshot(snapshot: Value) -> Self {
        let client = BackendClient::parse("http://127.0.0.1:9").expect("loopback URL");
        let mut app = Self::new(client);
        app.snapshot = Some(snapshot);
        app
    }

    fn refresh(&mut self) {
        match self.client.state() {
            Ok(snapshot) => {
                self.snapshot = Some(snapshot);
                self.error = None;
                self.notice = None;
            }
            Err(error) => self.error = Some(error.to_string()),
        }
    }

    fn act(&mut self, action: Value) {
        match self.client.action(&action) {
            Ok(value) => {
                let effects = value
                    .get("plugin_effects")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                if value.get("epoch").is_some() {
                    self.snapshot = Some(value);
                    self.error = None;
                    self.notice = None;
                    if matches!(
                        action.get("type").and_then(Value::as_str),
                        Some("submit" | "plugin_command")
                    ) {
                        self.draft.clear();
                    }
                    self.apply_plugin_effects(&effects);
                } else if let Some(error) = value.get("error").and_then(Value::as_str) {
                    self.error = Some(error.to_owned());
                }
            }
            Err(error) => self.error = Some(error.to_string()),
        }
    }

    fn apply_plugin_effects(&mut self, effects: &[Value]) {
        for effect in effects {
            match effect.get("type").and_then(Value::as_str).unwrap_or("") {
                "notify" => {
                    if let Some(text) = effect.get("text").and_then(Value::as_str) {
                        self.notice = Some(text.to_owned());
                    }
                }
                "apply_style" => {
                    if let (Some(name), Some(snapshot)) = (
                        effect.get("style").and_then(Value::as_str),
                        self.snapshot.as_mut(),
                    ) {
                        snapshot["style"] = json!(name);
                    }
                }
                "apply_theme" => {
                    if let (Some(name), Some(snapshot)) = (
                        effect.get("theme").and_then(Value::as_str),
                        self.snapshot.as_mut(),
                    ) {
                        snapshot["theme"] = json!(name);
                    }
                }
                _ => {}
            }
        }
    }

    fn submit_draft(&mut self) {
        let Some(snapshot) = self.snapshot.clone() else {
            return;
        };
        let prompt = self.draft.trim().to_owned();
        if prompt.is_empty() {
            return;
        }
        let command = snapshot
            .get("plugin_commands")
            .and_then(Value::as_array)
            .and_then(|commands| {
                commands.iter().find_map(|command| {
                    let slash_ok = command
                        .get("contexts")
                        .and_then(Value::as_array)
                        .is_some_and(|contexts| {
                            contexts
                                .iter()
                                .any(|context| context.as_str() == Some("slash"))
                        });
                    (slash_ok
                        && command.get("slash").and_then(Value::as_str) == Some(prompt.as_str()))
                    .then(|| command.get("id").and_then(Value::as_str).map(str::to_owned))
                    .flatten()
                })
            });
        if let Some(id) = command {
            self.act(json!({"type": "plugin_command", "id": id}));
        } else {
            self.act(json!({"type": "submit", "text": prompt}));
        }
    }

    fn apply_theme(&self, ctx: &egui::Context) {
        let theme_name = self
            .snapshot
            .as_ref()
            .and_then(|snapshot| snapshot.get("theme"))
            .and_then(Value::as_str)
            .unwrap_or("ayu-dark");
        let catalog = ThemeCatalog::bundled();
        let theme = catalog
            .get(theme_name)
            .unwrap_or_else(|_| catalog.get("ayu-dark").expect("default theme"));
        let colour = |role: &str| -> Color32 {
            let value = theme
                .tokens
                .role(role)
                .unwrap_or("#bfbdb6")
                .trim_start_matches('#');
            let byte =
                |index: usize| u8::from_str_radix(&value[index..index + 2], 16).unwrap_or(255);
            Color32::from_rgb(byte(0), byte(2), byte(4))
        };
        let mut visuals = if theme.dark {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        };
        visuals.panel_fill = colour("bg");
        visuals.window_fill = colour("surface-raised");
        visuals.extreme_bg_color = colour("surface");
        visuals.faint_bg_color = colour("surface");
        visuals.override_text_color = Some(colour("text"));
        visuals.widgets.inactive.bg_fill = colour("surface");
        visuals.widgets.inactive.weak_bg_fill = colour("surface");
        visuals.widgets.hovered.bg_fill = colour("selection");
        visuals.widgets.active.bg_fill = colour("selection");
        visuals.selection.bg_fill = colour("selection");
        visuals.hyperlink_color = colour("link");
        visuals.warn_fg_color = colour("warning");
        visuals.error_fg_color = colour("danger");
        ctx.set_visuals(visuals);
    }
}

fn ascii_ui(input: &str) -> String {
    input
        .replace('⟺', "<=>")
        .replace('∧', "&")
        .replace('→', "->")
        .replace('—', "-")
        .replace('·', "|")
}

fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or("")
}

fn plugin_security_labels(snapshot: &serde_json::Value) -> Vec<String> {
    let Some(plugins) = snapshot
        .get("plugin_projections")
        .and_then(|projections| projections.get("plugins"))
        .and_then(serde_json::Value::as_array)
    else {
        return Vec::new();
    };
    let mut lines = Vec::new();
    for plugin in plugins {
        let name = text(plugin, "name");
        let trust = plugin
            .get("trust_label")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("unsigned");
        let signature = plugin
            .get("signature")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("unknown");
        let isolation = plugin
            .get("isolation")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("unknown");
        let capabilities = plugin
            .get("declared_capabilities")
            .and_then(serde_json::Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(serde_json::Value::as_str)
                    .collect::<Vec<_>>()
                    .join(", ")
            })
            .unwrap_or_default();
        let mut line = format!("{name}: trust {trust} ({signature}) | isolation {isolation}");
        if !capabilities.is_empty() {
            line.push_str(&format!(" | capabilities {capabilities}"));
        }
        if let Some(warning) = plugin
            .get("isolation_warning")
            .and_then(serde_json::Value::as_str)
            .or_else(|| {
                plugin
                    .get("trust_warning")
                    .and_then(serde_json::Value::as_str)
            })
        {
            line.push_str(&format!(" | warning: {warning}"));
        }
        lines.push(line);
    }
    lines
}

fn status_label(status: &str) -> (&'static str, Color32) {
    match status {
        "streaming" => ("Streaming", Color32::from_rgb(230, 180, 80)),
        "permission" => ("Permission", Color32::from_rgb(255, 180, 84)),
        "idle" => ("Idle", Color32::from_rgb(98, 106, 115)),
        "stopped" => ("Stopped", Color32::from_rgb(217, 87, 87)),
        "error" => ("Error", Color32::from_rgb(217, 87, 87)),
        _ => ("Complete", Color32::from_rgb(127, 217, 98)),
    }
}

fn render_custom_pane_gui(
    ui: &mut egui::Ui,
    raw: &Value,
    palette: &DocumentPalette,
) -> Option<String> {
    let spec = match parse_custom_pane(raw) {
        Ok(spec) => spec,
        Err(error) => {
            ui.label(
                RichText::new(format!("Custom pane unavailable: {}", error.code()))
                    .italics()
                    .color(palette.muted),
            );
            return None;
        }
    };
    if !spec.supports(UiSurface::Gui) {
        ui.label(
            RichText::new(spec.fallback_text())
                .italics()
                .color(palette.muted),
        );
        return None;
    }
    ui.push_id(("custom-pane", spec.id.as_str()), |ui| {
        ui.label(RichText::new(&spec.title).strong().color(palette.accent));
        match &spec.render {
            PaneRender::Canvas(canvas) => {
                egui::Frame::group(ui.style())
                    .fill(palette.surface)
                    .stroke(egui::Stroke::new(1.0, palette.border))
                    .show(ui, |ui| {
                        for row in &canvas.rows {
                            ui.label(
                                RichText::new(row)
                                    .monospace()
                                    .color(palette.text)
                                    .background_color(palette.surface),
                            );
                        }
                    });
            }
            PaneRender::Scene(scene) => {
                let width = f32::from(spec.max_width) * 6.0;
                let height = f32::from(spec.max_height) * 8.0;
                let (rect, _) =
                    ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
                let painter = ui.painter_at(rect);
                render_custom_scene_painter(&painter, rect, &spec, &scene.primitives, palette);
                for primitive in &scene.primitives {
                    if let PanePrimitive::Text { text, .. } = primitive {
                        ui.label(RichText::new(text).small().color(palette.text));
                    }
                }
            }
            PaneRender::Html(_) => {
                ui.label(
                    RichText::new(spec.fallback_text())
                        .italics()
                        .color(palette.muted),
                );
            }
        }
        let mut triggered = None;
        if !spec.actions.is_empty() {
            ui.horizontal_wrapped(|ui| {
                for action in &spec.actions {
                    if ui
                        .button(RichText::new(action).small().color(palette.text))
                        .clicked()
                    {
                        triggered = Some(action.clone());
                    }
                }
            });
        }
        triggered
    })
    .inner
}

fn render_custom_scene_painter(
    painter: &egui::Painter,
    rect: egui::Rect,
    spec: &CustomPaneSpec,
    primitives: &[PanePrimitive],
    palette: &DocumentPalette,
) {
    let unit_x = rect.width() / f32::from(spec.max_width.max(1));
    let unit_y = rect.height() / f32::from(spec.max_height.max(1));
    let point =
        |x: u16, y: u16| rect.min + egui::vec2(f32::from(x) * unit_x, f32::from(y) * unit_y);
    for primitive in primitives {
        match primitive {
            PanePrimitive::Rect {
                x,
                y,
                width,
                height,
            } => {
                let min = point(*x, *y);
                let size = egui::vec2(f32::from(*width) * unit_x, f32::from(*height) * unit_y);
                painter.rect_filled(
                    egui::Rect::from_min_size(min, size),
                    0.0,
                    palette.accent.gamma_multiply(0.18),
                );
                painter.rect_stroke(
                    egui::Rect::from_min_size(min, size),
                    0.0,
                    egui::Stroke::new(1.0, palette.border),
                    egui::StrokeKind::Inside,
                );
            }
            PanePrimitive::Line { x1, y1, x2, y2 } => {
                painter.line_segment(
                    [point(*x1, *y1), point(*x2, *y2)],
                    egui::Stroke::new(1.0, palette.accent),
                );
            }
            PanePrimitive::Text { x, y, text } => {
                painter.text(
                    point(*x, *y),
                    egui::Align2::LEFT_TOP,
                    text,
                    egui::FontId::monospace(unit_y.max(8.0)),
                    palette.text,
                );
            }
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct DocumentPalette {
    text: Color32,
    muted: Color32,
    accent: Color32,
    surface: Color32,
    border: Color32,
    danger: Color32,
}

fn document_role_colour(visuals: &egui::Visuals, role: &str) -> Color32 {
    match role {
        "text" => visuals
            .override_text_color
            .unwrap_or_else(|| visuals.text_color()),
        "muted" => visuals.widgets.noninteractive.fg_stroke.color,
        "accent" => visuals.hyperlink_color,
        "surface" => visuals.faint_bg_color,
        "border" => visuals.widgets.inactive.bg_stroke.color,
        "danger" => visuals.error_fg_color,
        _ => visuals.text_color(),
    }
}

fn document_palette(ui: &egui::Ui) -> DocumentPalette {
    let visuals = ui.visuals();
    DocumentPalette {
        text: document_role_colour(visuals, "text"),
        muted: document_role_colour(visuals, "muted"),
        accent: document_role_colour(visuals, "accent"),
        surface: document_role_colour(visuals, "surface"),
        border: document_role_colour(visuals, "border"),
        danger: document_role_colour(visuals, "danger"),
    }
}

/// Resolve the shared UI document carried by a snapshot for the GUI surface.
///
/// # Errors
///
/// Returns a named document diagnostic when the document is malformed.
pub fn resolve_snapshot_ui_document(snapshot: &Value) -> Result<ResolvedDocument, DocumentError> {
    let document = match snapshot.get("ui_document").filter(|value| !value.is_null()) {
        Some(value) => UiDocument::parse_value(value)?,
        None => UiDocument::parse_str(automata_ui::document::fixtures::RESPONSIVE_PANELS)?,
    };
    document.resolve(snapshot, &SurfaceFeatures::new(UiSurface::Gui))
}

fn egui_key_token(key: egui::Key) -> String {
    match key {
        egui::Key::Enter => String::from("enter"),
        egui::Key::Escape => String::from("esc"),
        egui::Key::Tab => String::from("tab"),
        egui::Key::ArrowUp => String::from("up"),
        egui::Key::ArrowDown => String::from("down"),
        egui::Key::ArrowLeft => String::from("left"),
        egui::Key::ArrowRight => String::from("right"),
        egui::Key::Backspace => String::from("backspace"),
        egui::Key::Delete => String::from("delete"),
        egui::Key::Home => String::from("home"),
        egui::Key::End => String::from("end"),
        egui::Key::PageUp => String::from("pageup"),
        egui::Key::PageDown => String::from("pagedown"),
        other => format!("{other:?}").to_lowercase(),
    }
}

fn egui_key_spec_matches(spec: &str, key: egui::Key, modifiers: egui::Modifiers) -> bool {
    let lower = spec.to_lowercase();
    let parts: Vec<&str> = lower.split('+').collect();
    let Some((last, modifier_parts)) = parts.split_last() else {
        return false;
    };
    let (mut ctrl, mut alt, mut shift) = (false, false, false);
    for modifier in modifier_parts {
        match *modifier {
            "ctrl" | "control" => ctrl = true,
            "alt" | "meta" => alt = true,
            "shift" => shift = true,
            _ => return false,
        }
    }
    let actual_ctrl = modifiers.ctrl || modifiers.mac_cmd;
    let actual_alt = modifiers.alt;
    let actual_shift = modifiers.shift;
    if ctrl != actual_ctrl || alt != actual_alt {
        return false;
    }
    if last.len() > 1 && shift != actual_shift {
        return false;
    }
    let token = egui_key_token(key);
    if last.len() == 1 {
        token == *last
    } else {
        token == *last || (token == "escape" && *last == "esc")
    }
}

fn plugin_command_for_input(ctx: &egui::Context, snapshot: Option<&Value>) -> Option<String> {
    let snapshot = snapshot?;
    let commands = snapshot.get("plugin_commands").and_then(Value::as_array)?;
    ctx.input(|input| {
        input.events.iter().find_map(|event| {
            let egui::Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } = event
            else {
                return None;
            };
            commands.iter().find_map(|command| {
                let contexts_ok = command
                    .get("contexts")
                    .and_then(Value::as_array)
                    .is_some_and(|contexts| {
                        contexts.iter().any(|context| {
                            matches!(context.as_str(), Some("global" | "conversation"))
                        })
                    });
                if !contexts_ok {
                    return None;
                }
                let keys = command.get("keys").and_then(Value::as_array)?;
                keys.iter()
                    .filter_map(Value::as_str)
                    .any(|spec| egui_key_spec_matches(spec, *key, *modifiers))
                    .then(|| command.get("id").and_then(Value::as_str).map(str::to_owned))
                    .flatten()
            })
        })
    })
}

impl eframe::App for AutomataGui {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.ui_contents(ui);
    }
}

impl AutomataGui {
    /// Render the full application UI into `ui` (shared by eframe and kittest).
    pub fn ui_contents(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let ctx = &ctx;
        self.frame_count = self.frame_count.saturating_add(1);
        self.apply_theme(ctx);
        if self.last_poll.elapsed() >= Duration::from_millis(250) {
            self.refresh();
            self.last_poll = Instant::now();
        }
        ctx.request_repaint_after(Duration::from_millis(120));
        let escaped = ctx.input(|input| input.key_pressed(egui::Key::Escape));
        if escaped {
            if self.palette_open {
                self.palette_open = false;
            } else if self.help_open {
                self.help_open = false;
            } else if self.artifact.is_some() {
                self.artifact = None;
            }
        }
        let command = ctx.input(|input| input.modifiers.command && input.key_pressed(egui::Key::K));
        if command {
            self.palette_open = !self.palette_open;
            self.palette_query.clear();
        }
        let help_key = ctx.input(|input| input.key_pressed(egui::Key::F1));
        if help_key {
            self.help_open = true;
        }
        if !escaped
            && !command
            && !help_key
            && let Some(command_id) = plugin_command_for_input(ctx, self.snapshot.as_ref())
        {
            self.act(json!({"type": "plugin_command", "id": command_id}));
        }
        let Some(snapshot) = self.snapshot.clone() else {
            egui::CentralPanel::default().show(ui, |ui| {
                ui.centered_and_justified(|ui| {
                    ui.label("Connecting to Automata backend…");
                });
            });
            return;
        };
        let session = snapshot.get("session").cloned().unwrap_or(Value::Null);
        let status = snapshot
            .get("status")
            .and_then(Value::as_str)
            .unwrap_or("complete");
        let title = text(&session, "title");
        let (label, colour) = status_label(status);

        egui::Panel::top("topbar").exact_size(48.0).show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                if ui
                    .button("Sessions")
                    .on_hover_text("Toggle sessions")
                    .clicked()
                {
                    self.sidebar_open = !self.sidebar_open;
                }
                ui.label(RichText::new("automata / harness").monospace().strong());
                ui.separator();
                ui.label(RichText::new(title).strong());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Inspector").clicked() {
                        self.inspector_open = !self.inspector_open;
                    }
                    if ui.button("?").clicked() {
                        self.help_open = true;
                    }
                    if ui.button("Commands Ctrl K").clicked() {
                        self.palette_open = !self.palette_open;
                        self.palette_query.clear();
                    }
                    let style = snapshot
                        .get("style")
                        .and_then(Value::as_str)
                        .unwrap_or("loom");
                    let mut current = style.to_owned();
                    egui::ComboBox::new("style-picker", "Style")
                        .selected_text(match current.as_str() {
                            "folio" => "Folio",
                            "signal" => "Signal",
                            _ => "Loom",
                        })
                        .show_ui(ui, |ui| {
                            for (value, label) in
                                [("loom", "Loom"), ("folio", "Folio"), ("signal", "Signal")]
                            {
                                if ui
                                    .selectable_value(&mut current, value.to_owned(), label)
                                    .clicked()
                                {
                                    self.act(
                                        serde_json::json!({"type": "set_style", "style": value}),
                                    );
                                }
                            }
                        });
                    if status == "streaming" || status == "permission" {
                        if ui
                            .button(RichText::new("Stop").color(Color32::from_rgb(255, 180, 84)))
                            .clicked()
                        {
                            self.act(serde_json::json!({"type": "cancel"}));
                        }
                    }
                    ui.label(RichText::new(label).color(colour).strong());
                });
            });
        });

        if self.sidebar_open {
            egui::Panel::left("sessions")
                .default_size(240.0)
                .resizable(false)
                .show(ui, |ui| {
                    ui.heading(RichText::new("automata").monospace());
                    ui.label(RichText::new("automata-workspace").small());
                    if ui.button("+ New session").clicked() {
                        self.act(serde_json::json!({"type": "new_session"}));
                    }
                    ui.separator();
                    ui.label(RichText::new("SESSIONS").small().weak());
                    if let Some(sessions) = snapshot.get("sessions").and_then(Value::as_array) {
                        for item in sessions {
                            let active =
                                item.get("active").and_then(Value::as_bool).unwrap_or(false);
                            let id = text(item, "id");
                            let title = text(item, "title");
                            let cells = item.get("cells").and_then(Value::as_u64).unwrap_or(0);
                            let meta = if text(item, "status") == "permission" {
                                String::from("Approval needed")
                            } else if text(item, "status") == "error" {
                                String::from("Failed")
                            } else if cells > 0 {
                                format!("{cells} cells")
                            } else {
                                String::from("No messages")
                            };
                            let response = ui.selectable_label(active, format!("{title}\n{meta}"));
                            if response.clicked() {
                                self.act(
                                    serde_json::json!({"type": "select_session", "session": id}),
                                );
                            }
                        }
                    }
                    ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                        let context = snapshot.get("context").cloned().unwrap_or(Value::Null);
                        let percent = context.get("percent").and_then(Value::as_u64).unwrap_or(0);
                        ui.label(RichText::new(format!("Context {percent}%")).monospace());
                        ui.label(RichText::new("Rust web backend").small().weak());
                    });
                });
        }

        if self.inspector_open {
            egui::Panel::right("inspector")
                .default_size(330.0)
                .resizable(false)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        for (id, label) in [
                            ("context", "Context"),
                            ("repl", "REPL"),
                            ("run", "Run"),
                            ("plugins", "Plugins"),
                            ("automations", "Automations"),
                        ] {
                            if ui
                                .selectable_label(self.inspector_tab == id, label)
                                .clicked()
                            {
                                self.inspector_tab = id.to_owned();
                            }
                        }
                    });
                    ui.separator();
                    match self.inspector_tab.as_str() {
                        "repl" => {
                            ui.label(RichText::new("EXECUTIONS").small().weak());
                            if let Some(blocks) =
                                snapshot.get("transcript").and_then(Value::as_array)
                            {
                                for block in
                                    blocks.iter().filter(|block| text(block, "type") == "cell")
                                {
                                    ui.label(format!(
                                        "cell {} | {}",
                                        block.get("n").and_then(Value::as_u64).unwrap_or(0),
                                        text(block, "state")
                                    ));
                                }
                            }
                        }
                        "run" => {
                            let run = snapshot.get("run").cloned().unwrap_or(Value::Null);
                            ui.label(
                                RichText::new(format!("Run | {}", text(&run, "model")))
                                    .small()
                                    .weak(),
                            );
                            if let Some(events) = run.get("events").and_then(Value::as_array) {
                                for event in events {
                                    ui.label(RichText::new(text(event, "label")).strong());
                                    ui.label(RichText::new(text(event, "detail")).small().weak());
                                }
                            }
                        }
                        "plugins" => {
                            ui.label(RichText::new("Go UI plugins").small().weak());
                            if let Some(custom) = snapshot
                                .get("plugin_pane")
                                .and_then(|pane| pane.get("custom_pane"))
                            {
                                let palette = document_palette(ui);
                                if let Some(action) =
                                    render_custom_pane_gui(ui, custom, &palette)
                                {
                                    self.notice =
                                        Some(format!("Custom pane action {} requested", action));
                                }
                            }
                            if let Some(nodes) = snapshot
                                .get("plugin_pane")
                                .and_then(|pane| pane.get("scene"))
                                .and_then(|scene| scene.get("nodes"))
                                .and_then(Value::as_array)
                            {
                                for node in nodes {
                                    ui.label(RichText::new(text(node, "name")).strong());
                                    ui.label(RichText::new(text(node, "text")).small());
                                }
                            }
                            if let Some(plugins) = snapshot.get("plugins").and_then(Value::as_array)
                            {
                                for plugin in plugins {
                                    ui.label(RichText::new(text(plugin, "name")).strong());
                                    ui.label(
                                        RichText::new(text(plugin, "description")).small().weak(),
                                    );
                                }
                            }
                            for label in plugin_security_labels(&snapshot) {
                                ui.label(RichText::new(label).small().weak());
                            }
                        }
                        "automations" => {
                            let data = snapshot.get("automations").cloned().unwrap_or(Value::Null);
                            let paused = data.get("paused").and_then(Value::as_bool).unwrap_or(false);
                            ui.label(
                                RichText::new(if paused {
                                    "Durable automations | paused"
                                } else {
                                    "Durable automations | running"
                                })
                                .small()
                                .weak(),
                            );
                            if ui
                                .button(if paused { "Resume" } else { "Pause" })
                                .clicked()
                            {
                                self.act(json!({
                                    "type": if paused { "automation_resume" } else { "automation_pause" }
                                }));
                            }
                            if let Some(items) =
                                data.get("automations").and_then(Value::as_array)
                            {
                                for item in items {
                                    let id = text(item, "id");
                                    let enabled = item
                                        .get("enabled")
                                        .and_then(Value::as_bool)
                                        .unwrap_or(false);
                                    ui.label(
                                        RichText::new(format!(
                                            "{} | {} | last={}",
                                            text(item, "name"),
                                            if enabled { "enabled" } else { "disabled" },
                                            item.get("last_run")
                                                .map(|run| text(run, "status"))
                                                .unwrap_or("-"),
                                        ))
                                        .strong(),
                                    );
                                    ui.horizontal(|ui| {
                                        if ui.button("Run now").clicked() {
                                            self.act(json!({
                                                "type": "automation_run_now",
                                                "id": id,
                                            }));
                                        }
                                        if ui
                                            .button(if enabled { "Disable" } else { "Enable" })
                                            .clicked()
                                        {
                                            self.act(json!({
                                                "type": if enabled { "automation_disable" } else { "automation_enable" },
                                                "id": id,
                                            }));
                                        }
                                    });
                                }
                            }
                            if let Some(approvals) =
                                data.get("pending_approvals").and_then(Value::as_array)
                            {
                                for approval in approvals {
                                    let occurrence = text(approval, "id");
                                    ui.label(
                                        RichText::new(format!("Approval needed: {occurrence}"))
                                            .small()
                                            .strong(),
                                    );
                                    ui.horizontal(|ui| {
                                        if ui.button("Approve").clicked() {
                                            self.act(json!({
                                                "type": "automation_approve",
                                                "occurrence": occurrence,
                                                "approve": true,
                                            }));
                                        }
                                        if ui.button("Deny").clicked() {
                                            self.act(json!({
                                                "type": "automation_approve",
                                                "occurrence": occurrence,
                                                "approve": false,
                                            }));
                                        }
                                    });
                                }
                            }
                        }
                        _ => {
                            let context = snapshot.get("context").cloned().unwrap_or(Value::Null);
                            let percent =
                                context.get("percent").and_then(Value::as_u64).unwrap_or(0);
                            ui.label(format!("Context window {percent}%"));
                            if let Some(sections) =
                                context.get("sections").and_then(Value::as_array)
                            {
                                for section in sections {
                                    let tokens =
                                        section.get("tokens").and_then(Value::as_u64).unwrap_or(0);
                                    ui.label(format!("{}  {tokens}", text(section, "label")));
                                }
                            }
                            ui.separator();
                            ui.label(
                                RichText::new("ANNOTATIONS KEPT THROUGH COMPACTION")
                                    .small()
                                    .weak(),
                            );
                            let repl = snapshot.get("repl").cloned().unwrap_or(Value::Null);
                            if let Some(annotations) =
                                repl.get("annotations").and_then(Value::as_array)
                            {
                                for annotation in annotations {
                                    ui.label(RichText::new(text(annotation, "name")).monospace());
                                    ui.label(RichText::new(text(annotation, "summary")).small());
                                    ui.label(
                                        RichText::new(text(annotation, "state")).small().weak(),
                                    );
                                }
                            }
                        }
                    }
                });
        }

        egui::Panel::bottom("composer").show(ui, |ui| {
            let disabled = status == "streaming" || status == "permission";
            ui.add_enabled_ui(!disabled, |ui| {
                ui.horizontal(|ui| {
                    let response = ui.add(
                        egui::TextEdit::multiline(&mut self.draft)
                            .hint_text("Message the agent…")
                            .desired_rows(2)
                            .desired_width(f32::INFINITY),
                    );
                    let enter = response.has_focus()
                        && ui.input(|input| {
                            input.key_pressed(egui::Key::Enter) && !input.modifiers.shift
                        });
                    if ui
                        .add_enabled(!self.draft.trim().is_empty(), egui::Button::new("Send"))
                        .clicked()
                        || enter
                    {
                        self.submit_draft();
                    }
                });
            });
            ui.horizontal(|ui| {
                ui.label(RichText::new("AGENT").small().weak());
                ui.label("Default");
                let effort = snapshot.get("effort").cloned().unwrap_or(Value::Null);
                if let Some(offered) = effort.get("offered").and_then(Value::as_array) {
                    let current = text(&effort, "level");
                    let mut selected = current.to_owned();
                    egui::ComboBox::new("effort-picker", "Effort")
                        .selected_text(if selected.is_empty() {
                            "default"
                        } else {
                            current
                        })
                        .show_ui(ui, |ui| {
                            for level in offered.iter().filter_map(Value::as_str) {
                                if ui
                                    .selectable_value(&mut selected, level.to_owned(), level)
                                    .clicked()
                                {
                                    self.act(
                                        serde_json::json!({"type": "set_effort", "level": level}),
                                    );
                                }
                            }
                        });
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new("Enter send | Shift+Enter newline")
                            .small()
                            .weak(),
                    );
                });
            });
        });

        egui::CentralPanel::default().show(ui, |ui| {
            self.render_document_region(ui, &snapshot);
            if let Some(error) = &self.error {
                ui.colored_label(Color32::from_rgb(217, 87, 87), error);
            }
            if let Some(notice) = &self.notice {
                ui.label(RichText::new(notice).strong());
            }
            egui::ScrollArea::vertical()
                .stick_to_bottom(true)
                .show(ui, |ui| {
                    if let Some(blocks) = snapshot.get("transcript").and_then(Value::as_array) {
                        for (index, block) in blocks.iter().enumerate() {
                            ui.push_id(index, |ui| self.render_block(ui, block));
                            ui.add_space(10.0);
                        }
                    }
                });
        });

        if self.palette_open {
            let mut palette_open = self.palette_open;
            egui::Window::new("Command palette")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_TOP, [0.0, 80.0])
                .open(&mut palette_open)
                .show(ctx, |ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.palette_query)
                            .hint_text("Search commands…"),
                    );
                    let commands = [
                        ("new-session", "New session", "Create a fresh session"),
                        (
                            "toggle-inspector",
                            "Toggle inspector",
                            "Show or hide the inspector",
                        ),
                        ("style:loom", "Style: Loom", "Ink-blue working notebook"),
                        ("style:folio", "Style: Folio", "Editorial calm"),
                        ("style:signal", "Style: Signal", "High-contrast instrument"),
                        ("help", "Keyboard shortcuts", "Open help"),
                    ];
                    let query = self.palette_query.to_lowercase();
                    for (id, label, description) in commands {
                        if !query.is_empty()
                            && !label.to_lowercase().contains(&query)
                            && !description.to_lowercase().contains(&query)
                        {
                            continue;
                        }
                        if ui.button(format!("{label}  —  {description}")).clicked() {
                            self.palette_open = false;
                            match id {
                                "new-session" => {
                                    self.act(serde_json::json!({"type": "new_session"}))
                                }
                                "toggle-inspector" => self.inspector_open = !self.inspector_open,
                                "style:loom" | "style:folio" | "style:signal" => {
                                    let style = id.strip_prefix("style:").unwrap_or("loom");
                                    self.act(
                                        serde_json::json!({"type": "set_style", "style": style}),
                                    );
                                }
                                "help" => self.help_open = true,
                                _ => {}
                            }
                        }
                    }
                    let plugin_commands: Vec<(String, String, String)> = snapshot
                        .get("plugin_commands")
                        .and_then(Value::as_array)
                        .map(|items| {
                            items
                                .iter()
                                .filter(|command| {
                                    command.get("palette").and_then(Value::as_bool) == Some(true)
                                        && command
                                            .get("contexts")
                                            .and_then(Value::as_array)
                                            .is_some_and(|contexts| {
                                                contexts.iter().any(|context| {
                                                    context.as_str() == Some("palette")
                                                })
                                            })
                                })
                                .filter_map(|command| {
                                    let id = command.get("id").and_then(Value::as_str)?;
                                    let title =
                                        command.get("title").and_then(Value::as_str).unwrap_or(id);
                                    let description = command
                                        .get("description")
                                        .and_then(Value::as_str)
                                        .unwrap_or("");
                                    Some((
                                        id.to_owned(),
                                        format!("Plugin command: {title}"),
                                        description.to_owned(),
                                    ))
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                    for (id, label, description) in plugin_commands {
                        if !query.is_empty()
                            && !label.to_lowercase().contains(&query)
                            && !description.to_lowercase().contains(&query)
                        {
                            continue;
                        }
                        if ui.button(format!("{label}  —  {description}")).clicked() {
                            self.palette_open = false;
                            self.act(json!({"type": "plugin_command", "id": id}));
                        }
                    }
                });
            self.palette_open = palette_open;
        }
        if self.help_open {
            let mut help_open = self.help_open;
            egui::Window::new("Keyboard shortcuts")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .open(&mut help_open)
                .show(ctx, |ui| {
                    ui.label("Ctrl K - Command palette");
                    ui.label("Enter — Send prompt");
                    ui.label("Shift+Enter — New line");
                    ui.label("Esc — Close overlay");
                    ui.label("F1 — Open help");
                    ui.label("All controls remain reachable from the keyboard.");
                });
            self.help_open = help_open;
        }
        if let Some(artifact) = self.artifact.clone() {
            let mut open = true;
            egui::Window::new(text(&artifact, "title"))
                .collapsible(false)
                .resizable(true)
                .default_size([640.0, 420.0])
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .open(&mut open)
                .show(ctx, |ui| {
                    ui.label(
                        RichText::new(text(&artifact, "filename"))
                            .monospace()
                            .small(),
                    );
                    ui.separator();
                    ui.monospace(text(&artifact, "content"));
                });
            if !open {
                self.artifact = None;
            }
        }
    }
}

impl AutomataGui {
    fn render_document_region(&mut self, ui: &mut egui::Ui, snapshot: &Value) {
        match resolve_snapshot_ui_document(snapshot) {
            Ok(resolved) => {
                let palette = document_palette(ui);
                egui::Frame::group(ui.style())
                    .fill(palette.surface)
                    .stroke(egui::Stroke::new(1.0, palette.border))
                    .show(ui, |ui| {
                        let report = SurfaceFeatures::new(UiSurface::Gui).capability_report();
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                RichText::new("Shared UI document")
                                    .small()
                                    .strong()
                                    .color(palette.text),
                            );
                            ui.label(
                                RichText::new(format!(
                                    "schema {} | {} intrinsics | fallback {}",
                                    resolved.schema_version,
                                    report.supported.len(),
                                    resolved.fallback_count()
                                ))
                                .small()
                                .color(palette.muted),
                            );
                        });
                        ui.separator();
                        self.render_document_node(ui, &resolved.root, &palette);
                    });
                ui.add_space(8.0);
            }
            Err(error) => {
                ui.colored_label(
                    Color32::from_rgb(217, 87, 87),
                    format!("Shared UI document error: {} ({})", error, error.code()),
                );
                ui.add_space(8.0);
            }
        }
    }

    fn render_document_node(
        &mut self,
        ui: &mut egui::Ui,
        node: &ResolvedNode,
        palette: &DocumentPalette,
    ) {
        match node {
            ResolvedNode::Fallback { text, .. } => {
                ui.label(RichText::new(text).italics().color(palette.danger));
            }
            ResolvedNode::Rendered {
                id,
                kind,
                text,
                title,
                action,
                hints,
                props,
                children,
                items,
            } => {
                ui.push_id(["ui-document", id.as_str()], |ui| {
                    let label = hints
                        .get("gui.aria-label")
                        .map(String::as_str)
                        .or(title.as_deref())
                        .or(text.as_deref())
                        .unwrap_or(id.as_str());
                    match kind {
                        Intrinsic::Stack
                        | Intrinsic::Column
                        | Intrinsic::Box
                        | Intrinsic::Border
                        | Intrinsic::Card => {
                            if *kind == Intrinsic::Card {
                                egui::Frame::group(ui.style())
                                    .fill(palette.surface)
                                    .stroke(egui::Stroke::new(1.0, palette.border))
                                    .show(ui, |ui| {
                                        self.render_document_container(
                                            ui,
                                            title.as_deref(),
                                            text.as_deref(),
                                            children,
                                            palette,
                                        );
                                    });
                            } else {
                                self.render_document_container(
                                    ui,
                                    title.as_deref(),
                                    text.as_deref(),
                                    children,
                                    palette,
                                );
                            }
                        }
                        Intrinsic::Row | Intrinsic::TabStrip => {
                            self.render_document_row(
                                ui,
                                *kind,
                                title.as_deref(),
                                text.as_deref(),
                                children,
                                items,
                                palette,
                            );
                        }
                        Intrinsic::Text | Intrinsic::Markdown | Intrinsic::Toast => {
                            if let Some(title) = title {
                                ui.label(RichText::new(title).strong().color(palette.text));
                            }
                            if let Some(text) = text {
                                ui.label(RichText::new(text).color(palette.text));
                            }
                            for child in children {
                                self.render_document_node(ui, child, palette);
                            }
                        }
                        Intrinsic::HoverCard => {
                            if let Some(title) = title {
                                ui.label(
                                    RichText::new(title).small().strong().color(palette.muted),
                                );
                            }
                            if let Some(text) = text {
                                ui.label(RichText::new(text).italics().color(palette.text));
                            }
                        }
                        Intrinsic::Button => {
                            let button_label =
                                text.as_deref().or(title.as_deref()).unwrap_or(label);
                            if ui
                                .add(egui::Button::new(
                                    RichText::new(button_label).color(palette.text),
                                ))
                                .clicked()
                            {
                                if let Some(action) = action {
                                    self.act_document_action(*action, props);
                                }
                            }
                        }
                        Intrinsic::List | Intrinsic::Tree => {
                            self.render_document_row(
                                ui,
                                *kind,
                                title.as_deref(),
                                text.as_deref(),
                                children,
                                items,
                                palette,
                            );
                        }
                        Intrinsic::Code | Intrinsic::Diff => {
                            if let Some(text) = text {
                                ui.label(RichText::new(text).monospace().color(palette.text));
                            }
                        }
                        Intrinsic::Separator => {
                            ui.separator();
                        }
                        Intrinsic::Progress => {
                            let max = props
                                .get("max")
                                .map(Scalar::as_text)
                                .and_then(|value| value.parse::<f64>().ok())
                                .unwrap_or(100.0)
                                .max(1.0);
                            let value = props
                                .get("value")
                                .map(Scalar::as_text)
                                .and_then(|value| value.parse::<f64>().ok())
                                .or_else(|| {
                                    text.as_deref().and_then(|value| value.parse::<f64>().ok())
                                })
                                .unwrap_or(0.0)
                                .clamp(0.0, max);
                            ui.add(
                                egui::ProgressBar::new((value / max) as f32)
                                    .desired_width(180.0)
                                    .text(format!("{} / {}", value as u64, max as u64)),
                            );
                        }
                        Intrinsic::Input | Intrinsic::Select => {
                            let mut value = text.clone().unwrap_or_default();
                            if *kind == Intrinsic::Input {
                                ui.add(
                                    egui::TextEdit::singleline(&mut value)
                                        .hint_text(label)
                                        .desired_width(180.0),
                                );
                            } else {
                                ui.label(
                                    RichText::new(format!("{label}: {value}")).color(palette.text),
                                );
                            }
                        }
                        Intrinsic::Toggle => {
                            let mut checked = props
                                .get("checked")
                                .map(Scalar::as_text)
                                .is_some_and(|value| value == "true" || value == "1");
                            if ui
                                .checkbox(&mut checked, text.as_deref().unwrap_or(label))
                                .changed()
                            {
                                if let Some(action) = action {
                                    self.act_document_action(*action, props);
                                }
                            }
                        }
                        Intrinsic::Overlay | Intrinsic::Modal | Intrinsic::Table => {
                            egui::Frame::group(ui.style())
                                .fill(palette.surface)
                                .stroke(egui::Stroke::new(1.0, palette.border))
                                .show(ui, |ui| {
                                    self.render_document_container(
                                        ui,
                                        title.as_deref(),
                                        text.as_deref(),
                                        children,
                                        palette,
                                    );
                                });
                        }
                        Intrinsic::SceneRef => {
                            ui.label(
                                RichText::new(
                                    text.as_deref().unwrap_or("Embedded scene unavailable"),
                                )
                                .italics()
                                .color(palette.danger),
                            );
                        }
                    }
                });
            }
        }
    }

    fn render_document_container(
        &mut self,
        ui: &mut egui::Ui,
        title: Option<&str>,
        text: Option<&str>,
        children: &[ResolvedNode],
        palette: &DocumentPalette,
    ) {
        if let Some(title) = title {
            ui.label(RichText::new(title).strong().color(palette.accent));
        }
        if let Some(text) = text {
            ui.label(RichText::new(text).color(palette.text));
        }
        for child in children {
            self.render_document_node(ui, child, palette);
        }
    }

    fn render_document_row(
        &mut self,
        ui: &mut egui::Ui,
        kind: Intrinsic,
        title: Option<&str>,
        text: Option<&str>,
        children: &[ResolvedNode],
        items: &[ResolvedItem],
        palette: &DocumentPalette,
    ) {
        if let Some(title) = title {
            ui.label(RichText::new(title).strong().color(palette.accent));
        }
        if let Some(text) = text {
            ui.label(RichText::new(text).color(palette.text));
        }
        ui.horizontal_wrapped(|ui| {
            for (index, item) in items.iter().enumerate() {
                ui.push_id(index, |ui| {
                    if kind == Intrinsic::TabStrip {
                        let response = ui.selectable_label(
                            item.active,
                            RichText::new(&item.text).color(if item.active {
                                palette.accent
                            } else {
                                palette.text
                            }),
                        );
                        if response.clicked() {
                            self.act(json!({"type": "select_session", "session": item.id}));
                        }
                    } else {
                        ui.label(RichText::new(&item.text).color(palette.text));
                    }
                });
            }
            for child in children {
                self.render_document_node(ui, child, palette);
            }
        });
    }

    fn act_document_action(
        &mut self,
        action: ActionId,
        props: &std::collections::BTreeMap<String, Scalar>,
    ) {
        match action {
            ActionId::NewSession => self.act(json!({"type": "new_session"})),
            ActionId::Cancel => self.act(json!({"type": "cancel"})),
            ActionId::Submit => {
                self.submit_draft();
            }
            ActionId::SelectSession => {
                if let Some(session) = props.get("session").map(Scalar::as_text) {
                    self.act(json!({"type": "select_session", "session": session}));
                }
            }
            ActionId::Toggle => {
                self.inspector_open = !self.inspector_open;
            }
            ActionId::Dismiss => {
                self.error = None;
            }
            ActionId::CloseSessionTab => {
                if let Some(session) = props.get("session").map(Scalar::as_text) {
                    self.act(json!({"type": "close_session_tab", "session": session}));
                }
            }
            _ => {}
        }
    }
}

impl AutomataGui {
    fn render_block(&mut self, ui: &mut egui::Ui, block: &Value) {
        match text(block, "type") {
            "user" => {
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    ui.label(RichText::new("YOU").small().weak());
                    ui.label(text(block, "text"));
                });
            }
            "thought" => {
                let preview = text(block, "text").lines().next().unwrap_or("");
                ui.collapsing(format!("Thought  {preview}"), |ui| {
                    ui.label(text(block, "text"));
                    ui.label(
                        RichText::new("Working note — not a verified explanation.")
                            .small()
                            .weak(),
                    );
                });
            }
            "say" => {
                let kind = text(block, "say_kind");
                let title = text(block, "title");
                if !title.is_empty() {
                    ui.label(RichText::new(title.to_uppercase()).small().strong());
                }
                match kind {
                    "math" => {
                        egui::Frame::group(ui.style()).show(ui, |ui| {
                            ui.vertical_centered(|ui| {
                                ui.label(RichText::new(ascii_ui(text(block, "text"))).size(22.0));
                                ui.label(RichText::new(text(block, "caption")).small().weak());
                            });
                        });
                    }
                    "diagram" => {
                        egui::Frame::group(ui.style()).show(ui, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                if let Some(labels) = block.get("labels").and_then(Value::as_array)
                                {
                                    for (index, label) in
                                        labels.iter().filter_map(Value::as_str).enumerate()
                                    {
                                        if index > 0 {
                                            ui.label("->");
                                        }
                                        egui::Frame::group(ui.style()).show(ui, |ui| {
                                            ui.label(ascii_ui(label));
                                        });
                                    }
                                }
                            });
                            ui.label(
                                RichText::new(ascii_ui(text(block, "caption")))
                                    .small()
                                    .weak(),
                            );
                        });
                    }
                    _ => {
                        for line in text(block, "text").lines() {
                            let line = line.trim();
                            if line.is_empty() {
                                continue;
                            }
                            if let Some(heading) = line.strip_prefix("## ") {
                                ui.heading(heading);
                            } else if let Some(item) = line.strip_prefix("- ") {
                                ui.label(format!("• {item}"));
                            } else {
                                ui.label(line.replace("**", "").replace('`', ""));
                            }
                        }
                        if let Some(artifacts) = block.get("artifacts").and_then(Value::as_array) {
                            ui.horizontal_wrapped(|ui| {
                                for artifact in artifacts {
                                    if ui
                                        .button(format!(
                                            "{} — {}",
                                            text(artifact, "title"),
                                            text(artifact, "summary")
                                        ))
                                        .clicked()
                                    {
                                        self.artifact = Some(artifact.clone());
                                    }
                                }
                            });
                        }
                    }
                }
            }
            "closing" => {
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    for line in text(block, "prose").lines() {
                        let line = line.trim();
                        if !line.is_empty() {
                            ui.label(line.replace("**", "").replace('`', ""));
                        }
                    }
                    ui.label(RichText::new("Closing").small().strong());
                    for line in text(block, "summary").lines() {
                        let line = line.trim();
                        if !line.is_empty() {
                            ui.label(line.replace("**", "").replace('`', ""));
                        }
                    }
                    for (label, key) in [("Suggestions", "suggestions"), ("Questions", "questions")]
                    {
                        let items = block
                            .get(key)
                            .and_then(Value::as_array)
                            .map(|entries| {
                                entries
                                    .iter()
                                    .filter_map(Value::as_str)
                                    .filter(|entry| !entry.trim().is_empty())
                                    .collect::<Vec<_>>()
                            })
                            .unwrap_or_default();
                        if items.is_empty() {
                            continue;
                        }
                        ui.label(RichText::new(label).small().strong());
                        for item in items {
                            ui.label(format!("• {item}"));
                        }
                    }
                });
            }
            "cell" => {
                let n = block.get("n").and_then(Value::as_u64).unwrap_or(0);
                let state = text(block, "state");
                let label = match state {
                    "error" => "FAILED",
                    "cancelled" => "CANCELLED",
                    "running" => "RUNNING",
                    _ => "DONE",
                };
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("REPL cell {n} | {label}"))
                                .monospace()
                                .small(),
                        );
                        if let Some(of) = block.get("rerun_of").and_then(Value::as_u64) {
                            ui.label(RichText::new(format!("rerun of cell {of}")).small().weak());
                        }
                        if state == "ok" && ui.button("Rerun").clicked() {
                            self.act(serde_json::json!({"type": "rerun", "cell": n}));
                        }
                    });
                    ui.monospace(text(block, "code"));
                    if !text(block, "stdout").is_empty() {
                        ui.separator();
                        ui.monospace(text(block, "stdout").trim_end());
                    }
                    if !text(block, "result").is_empty() {
                        ui.label(
                            RichText::new(format!("=> {}", text(block, "result"))).monospace(),
                        );
                    }
                    if !text(block, "traceback").is_empty() {
                        ui.collapsing("Traceback", |ui| {
                            ui.monospace(text(block, "traceback"));
                        });
                    }
                });
            }
            "permission" => {
                let state = text(block, "state").to_owned();
                let id = text(block, "id").to_owned();
                let action = text(block, "action").to_owned();
                let ask = text(block, "ask").to_owned();
                let options: Vec<String> = block
                    .get("options")
                    .and_then(Value::as_array)
                    .map(|items| {
                        items
                            .iter()
                            .filter_map(Value::as_str)
                            .map(str::to_owned)
                            .collect()
                    })
                    .unwrap_or_default();
                let answer = text(block, "answer").to_owned();
                if action == "operator.ask" {
                    egui::Frame::group(ui.style()).show(ui, |ui| {
                        let heading = match state.as_str() {
                            "answered" => "Question answered",
                            "declined" => "Question declined",
                            "expired" => "Question expired",
                            "cancelled" => "Question cancelled",
                            _ => "Question pending",
                        };
                        ui.label(RichText::new(heading).strong());
                        ui.heading(ask);
                        if !answer.is_empty() {
                            ui.label(format!("Answer: {answer}"));
                        }
                        if state == "pending" {
                            if options.is_empty() {
                                ui.horizontal(|ui| {
                                    ui.text_edit_singleline(&mut self.question_answer);
                                    if ui.button("Send").clicked() {
                                        let text = self.question_answer.trim().to_owned();
                                        if !text.is_empty() {
                                            self.act(serde_json::json!({"type": "ask_answer", "question": id, "text": text}));
                                            self.question_answer.clear();
                                        }
                                    }
                                    if ui.button("Decline").clicked() {
                                        self.act(serde_json::json!({"type": "ask_answer", "question": id, "decline": true}));
                                    }
                                });
                            } else {
                                for (index, option) in options.iter().enumerate() {
                                    if ui.button(format!("{}. {option}", index + 1)).clicked() {
                                        self.act(serde_json::json!({"type": "ask_answer", "question": id, "index": index}));
                                    }
                                }
                                if ui.button("Decline").clicked() {
                                    self.act(serde_json::json!({"type": "ask_answer", "question": id, "decline": true}));
                                }
                            }
                        }
                    });
                } else {
                    egui::Frame::group(ui.style()).show(ui, |ui| {
                        let heading = match state.as_str() {
                            "approved" => "Permission approved",
                            "denied" => "Permission denied",
                            _ => "Permission pending",
                        };
                        ui.label(RichText::new(heading).strong());
                        ui.heading(ask);
                        ui.label(format!("action: {}   resource: {}", action, text(block, "resource")));
                        for (label, key) in [
                            ("requesting", "requesting"),
                            ("need", "need"),
                            ("pattern", "pattern"),
                            ("consequence", "consequence"),
                            ("winning rule", "winning_rule"),
                            ("default", "default"),
                        ] {
                            let value = text(block, key);
                            if !value.is_empty() {
                                ui.label(format!("{label}: {value}"));
                            }
                        }
                        if let Some(layers) = block.get("source_layers").and_then(Value::as_array) {
                            let joined = layers
                                .iter()
                                .filter_map(Value::as_str)
                                .collect::<Vec<_>>()
                                .join(", ");
                            if !joined.is_empty() {
                                ui.label(format!("source: {joined}"));
                            }
                        }
                        if state == "pending" {
                            ui.horizontal(|ui| {
                                if ui.button("Deny").clicked() {
                                    self.act(serde_json::json!({"type": "permission_answer", "permission": id, "decision": "deny"}));
                                }
                                if ui.button("Approve once").clicked() {
                                    self.act(serde_json::json!({"type": "permission_answer", "permission": id, "decision": "once"}));
                                }
                                if ui.button("Session").clicked() {
                                    self.act(serde_json::json!({"type": "permission_answer", "permission": id, "decision": "session"}));
                                }
                                if ui.button("Workspace").clicked() {
                                    self.act(serde_json::json!({"type": "permission_answer", "permission": id, "decision": "workspace"}));
                                }
                                if ui.button("Global").clicked() {
                                    self.act(serde_json::json!({"type": "permission_answer", "permission": id, "decision": "global"}));
                                }
                            });
                        }
                    });
                }
            }
            _ => {
                ui.label(text(block, "text"));
            }
        }
    }
}

/// Run the GUI event loop.
///
/// # Errors
///
/// Returns an eframe startup error.
pub fn run(client: BackendClient) -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([720.0, 520.0])
            .with_title("Automata"),
        ..Default::default()
    };
    eframe::run_native(
        "Automata",
        options,
        Box::new(move |_cc| Ok(Box::new(AutomataGui::new(client)))),
    )
}

/// Advertise the shared UI document intrinsics supported by the GUI.
#[must_use]
pub fn ui_document_capabilities() -> automata_ui::document::CapabilityReport {
    automata_ui::document::SurfaceFeatures::new(automata_ui::document::UiSurface::Gui)
        .capability_report()
}

/// Parse and validate one shared UI document and resolve it for the GUI.
///
/// # Errors
///
/// Returns a named document diagnostic when the document is malformed.
pub fn resolve_ui_document(
    input: &str,
    snapshot: &serde_json::Value,
) -> Result<automata_ui::document::ResolvedDocument, automata_ui::document::DocumentError> {
    let document = automata_ui::document::UiDocument::parse_str(input)?;
    document.resolve(
        snapshot,
        &automata_ui::document::SurfaceFeatures::new(automata_ui::document::UiSurface::Gui),
    )
}

#[cfg(test)]
mod tests {
    use super::{document_role_colour, plugin_security_labels, status_label, text};
    use eframe::egui::{Color32, Visuals};
    use serde_json::json;

    #[test]
    fn status_labels_cover_every_ui_state() {
        for (state, expected) in [
            ("streaming", "Streaming"),
            ("permission", "Permission"),
            ("idle", "Idle"),
            ("stopped", "Stopped"),
            ("error", "Error"),
            ("complete", "Complete"),
        ] {
            assert_eq!(status_label(state).0, expected);
        }
    }

    #[test]
    fn text_reads_json_fields() {
        let value = json!({"title": "hello"});
        assert_eq!(text(&value, "title"), "hello");
        assert_eq!(text(&value, "missing"), "");
    }

    #[test]
    fn document_palette_maps_theme_roles_to_egui_visuals() {
        let mut visuals = Visuals::dark();
        visuals.override_text_color = Some(Color32::from_rgb(1, 2, 3));
        visuals.widgets.noninteractive.fg_stroke.color = Color32::from_rgb(4, 5, 6);
        visuals.hyperlink_color = Color32::from_rgb(7, 8, 9);
        visuals.faint_bg_color = Color32::from_rgb(10, 11, 12);
        visuals.widgets.inactive.bg_stroke.color = Color32::from_rgb(13, 14, 15);
        visuals.error_fg_color = Color32::from_rgb(16, 17, 18);
        assert_eq!(
            document_role_colour(&visuals, "text"),
            Color32::from_rgb(1, 2, 3)
        );
        assert_eq!(
            document_role_colour(&visuals, "muted"),
            Color32::from_rgb(4, 5, 6)
        );
        assert_eq!(
            document_role_colour(&visuals, "accent"),
            Color32::from_rgb(7, 8, 9)
        );
        assert_eq!(
            document_role_colour(&visuals, "surface"),
            Color32::from_rgb(10, 11, 12)
        );
        assert_eq!(
            document_role_colour(&visuals, "border"),
            Color32::from_rgb(13, 14, 15)
        );
        assert_eq!(
            document_role_colour(&visuals, "danger"),
            Color32::from_rgb(16, 17, 18)
        );
    }
    #[test]
    fn plugin_security_labels_surface_trust_isolation_and_warnings() {
        let snapshot = json!({
            "plugin_projections": {
                "plugins": [
                    {
                        "name": "signed",
                        "trust_label": "signed:acme",
                        "signature": "verified",
                        "isolation": "sandbox:landlock",
                        "declared_capabilities": ["tool:register", "ui:pane"]
                    },
                    {
                        "name": "loose",
                        "trust_label": "unsigned",
                        "signature": "unsigned",
                        "isolation": "unsandboxed",
                        "isolation_warning": "runs UNSANDBOXED"
                    }
                ]
            }
        });
        let labels = plugin_security_labels(&snapshot);
        assert_eq!(labels.len(), 2);
        assert!(labels[0].contains("signed:acme"), "{labels:?}");
        assert!(labels[0].contains("sandbox:landlock"), "{labels:?}");
        assert!(labels[0].contains("tool:register"), "{labels:?}");
        assert!(labels[1].contains("unsigned"), "{labels:?}");
        assert!(labels[1].contains("runs UNSANDBOXED"), "{labels:?}");
    }
}

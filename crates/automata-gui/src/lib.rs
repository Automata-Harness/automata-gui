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

pub mod tokens;

use std::time::{Duration, Instant};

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
    rename_draft: String,
    confirm_delete: bool,
    queue_next_round: bool,
    slash_index: usize,
    slash_dismissed: bool,
    rewind_dialog: Option<GuiRewind>,
    rewind_restore_workspace: bool,
    goal_objective: String,
    goal_evidence: String,
    graph_filter: String,
    search_query: String,
    session_search_query: String,
    session_search_retention_days: String,
    session_filter: String,
    subagent_filter: String,
    subagent_selected: usize,
    attach_path: String,
    attachments: Vec<Value>,
    attachment_preview: Option<String>,
    attachments_open: bool,
    retry_action: Option<Value>,
    terminal_selected: Option<String>,
    workspace_view: String,
    replay_review: Option<(String, String)>,
    reduced_motion: bool,
    poll_backend: bool,
    document_read_only: bool,
    expanded_cells: std::collections::BTreeSet<String>,
    collapsed_cells: std::collections::BTreeSet<String>,
    cell_session: Option<String>,
}

fn gui_style_name(snapshot: &Value) -> &str {
    snapshot
        .get("style")
        .and_then(Value::as_str)
        .unwrap_or("loom")
}

fn gui_cell_key(block: &Value) -> String {
    let id = text(block, "id");
    if !id.is_empty() {
        format!("id:{id}")
    } else {
        format!(
            "cell:{}",
            block.get("n").and_then(Value::as_u64).unwrap_or(0)
        )
    }
}

fn gui_run_key(terminal_id: &str, run_id: &str) -> String {
    format!("run:{terminal_id}:{run_id}")
}

fn gui_cell_default_open(block: &Value) -> bool {
    text(block, "state") == "error"
}

fn gui_cell_summary(block: &Value) -> String {
    let mut parts = Vec::new();
    let stdout_lines = text(block, "stdout").trim_end().lines().count();
    if stdout_lines > 0 {
        parts.push(format!(
            "{stdout_lines} stdout {}",
            if stdout_lines == 1 { "line" } else { "lines" }
        ));
    }
    if !text(block, "result").trim().is_empty() {
        parts.push(String::from("result"));
    }
    if !text(block, "traceback").trim().is_empty() {
        parts.push(String::from("traceback"));
    }
    let annotations = block
        .get("annotations")
        .and_then(Value::as_array)
        .map_or(0, Vec::len);
    if annotations > 0 {
        parts.push(format!(
            "{annotations} {}",
            if annotations == 1 {
                "annotation"
            } else {
                "annotations"
            }
        ));
    }
    parts.join(" | ")
}

fn gui_cell_live_tail(block: &Value) -> String {
    let lines: Vec<&str> = text(block, "stdout")
        .trim_end()
        .lines()
        .filter(|line| !line.trim().is_empty())
        .collect();
    let start = lines.len().saturating_sub(3);
    lines[start..].join("\n")
}

fn gui_run_summary(events: &[Value]) -> String {
    let mut output_lines = 0usize;
    let mut semantic_count = 0usize;
    let mut has_exception = false;
    for event in events {
        let kind = event.get("kind").and_then(Value::as_str).unwrap_or("");
        let payload = event.get("payload").unwrap_or(&Value::Null);
        match kind {
            "output_delta" => {
                output_lines += payload
                    .get("text")
                    .and_then(Value::as_str)
                    .map_or(0, |text| text.lines().count());
            }
            "semantic_cell" => semantic_count += 1,
            "run_finished" => {
                if payload
                    .get("exception")
                    .and_then(Value::as_str)
                    .is_some_and(|value| !value.trim().is_empty())
                {
                    has_exception = true;
                }
            }
            _ => {}
        }
    }
    let mut parts = Vec::new();
    if output_lines > 0 {
        parts.push(format!(
            "{output_lines} stdout {}",
            if output_lines == 1 { "line" } else { "lines" }
        ));
    }
    if semantic_count > 0 {
        parts.push(format!("{semantic_count} semantic"));
    }
    if has_exception {
        parts.push(String::from("exception"));
    }
    parts.join(" | ")
}

fn gui_snapshot_cell_states(snapshot: &Value) -> Vec<(String, bool)> {
    let mut states = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    let mut push = |key: String, default_open: bool| {
        if seen.insert(key.clone()) {
            states.push((key, default_open));
        }
    };
    if let Some(blocks) = snapshot.get("transcript").and_then(Value::as_array) {
        for block in blocks {
            if text(block, "type") == "cell" {
                push(gui_cell_key(block), gui_cell_default_open(block));
            }
        }
    }
    if let Some(terminals) = snapshot.get("terminals").and_then(Value::as_array) {
        for terminal in terminals {
            let terminal_id = terminal.get("id").and_then(Value::as_str).unwrap_or("main");
            let mut order: Vec<String> = Vec::new();
            let mut run_states: std::collections::BTreeMap<String, String> =
                std::collections::BTreeMap::new();
            for event in terminal
                .get("events")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                let kind = event.get("kind").and_then(Value::as_str).unwrap_or("");
                let payload = event.get("payload").unwrap_or(&Value::Null);
                let run_id = payload
                    .get("run_id")
                    .and_then(Value::as_str)
                    .or_else(|| event.get("run_id").and_then(Value::as_str));
                if let Some(run_id) = run_id {
                    if !run_states.contains_key(run_id) {
                        order.push(run_id.to_owned());
                        run_states.insert(run_id.to_owned(), String::from("running"));
                    }
                    if kind == "run_finished" {
                        let state = payload
                            .get("run_state")
                            .and_then(Value::as_str)
                            .unwrap_or("ok");
                        run_states.insert(run_id.to_owned(), state.to_owned());
                    } else if kind == "run_started" {
                        let state = payload
                            .get("state")
                            .and_then(Value::as_str)
                            .unwrap_or("running");
                        run_states.insert(run_id.to_owned(), state.to_owned());
                    }
                }
            }
            for run_id in order {
                let state = run_states.get(&run_id).map_or("running", String::as_str);
                push(gui_run_key(terminal_id, &run_id), state == "error");
            }
        }
    }
    states
}

fn gui_style_choices(snapshot: &Value) -> Vec<(String, String)> {
    let mut choices = vec![
        (String::from("loom"), String::from("Loom")),
        (String::from("folio"), String::from("Folio")),
        (String::from("signal"), String::from("Signal")),
        (String::from("atrium"), String::from("Atrium")),
        (String::from("foundry"), String::from("Foundry")),
        (String::from("nocturne"), String::from("Nocturne")),
        (String::from("pulse"), String::from("Pulse")),
    ];
    if let Some(styles) = snapshot
        .get("plugin_control")
        .and_then(|control| control.get("styles"))
        .and_then(Value::as_array)
    {
        for style in styles {
            let Some(name) = style.get("name").and_then(Value::as_str) else {
                continue;
            };
            let label = style
                .get("label")
                .and_then(Value::as_str)
                .filter(|value| !value.is_empty())
                .unwrap_or(name);
            if let Some(existing) = choices.iter_mut().find(|(item, _)| item == name) {
                existing.1 = label.to_owned();
            } else {
                choices.push((name.to_owned(), label.to_owned()));
            }
        }
    }
    choices
}

fn gui_style_theme(name: &str) -> Option<&'static str> {
    match name {
        "atrium" => Some("catppuccin-latte"),
        "foundry" => Some("ember"),
        "nocturne" => Some("rose-pine"),
        "pulse" => Some("signal"),
        _ => None,
    }
}

fn gui_resolved_theme(snapshot: &Value) -> automata_ui::Theme {
    let style = gui_style_name(snapshot);
    let base = gui_style_theme(style).map_or_else(
        || {
            snapshot
                .get("theme")
                .and_then(Value::as_str)
                .map_or_else(tokens::default_theme, tokens::theme_from_name)
        },
        tokens::theme_from_name,
    );
    if style == "pulse" {
        tokens::pulse_theme(&base)
    } else {
        base
    }
}

fn initial_workspace_view() -> String {
    match std::env::var("AUTOMATA_GUI_VIEW")
        .ok()
        .filter(|value| !value.is_empty())
        .as_deref()
    {
        Some("terminals") => String::from("terminals"),
        Some("context") => String::from("context"),
        Some("instructions") => String::from("instructions"),
        Some("symbols") => String::from("symbols"),
        Some("subagents") => String::from("subagents"),
        Some("debug") => String::from("debug"),
        _ => String::from("conversation"),
    }
}

fn initial_terminal_selection() -> Option<String> {
    std::env::var("AUTOMATA_GUI_TERMINAL")
        .ok()
        .filter(|value| !value.is_empty())
}

fn gui_preferences_path() -> Option<std::path::PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|value| !value.is_empty())
        .map(std::path::PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME").map(|home| std::path::PathBuf::from(home).join(".config"))
        })?;
    Some(base.join("automata").join("gui").join("preferences.toml"))
}

fn load_style_preference() -> Option<String> {
    let text = std::fs::read_to_string(gui_preferences_path()?).ok()?;
    for line in text.lines() {
        if let Some((key, value)) = line.split_once('=')
            && key.trim() == "style"
        {
            let style = value.trim().trim_matches('"').to_owned();
            if !style.is_empty() {
                return Some(style);
            }
        }
    }
    None
}

fn save_style_preference(style: &str) {
    let Some(path) = gui_preferences_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(path, format!("style = \"{style}\"\n"));
}

fn apply_gui_env_overrides(snapshot: &mut Value) {
    if let Some(style) = std::env::var("AUTOMATA_GUI_STYLE")
        .ok()
        .filter(|value| !value.is_empty())
    {
        if let Some(theme) = gui_style_theme(&style) {
            snapshot["theme"] = json!(theme);
        }
        snapshot["style"] = json!(style);
    }
    if let Some(theme) = std::env::var("AUTOMATA_GUI_THEME")
        .ok()
        .filter(|value| !value.is_empty())
    {
        snapshot["theme"] = json!(theme);
    }
    if std::env::var("AUTOMATA_GUI_OBSERVER").is_ok_and(|value| value == "1") {
        snapshot["read_only"] = json!(true);
        snapshot["observer"] = json!(true);
    }
}

/// Pending rewrite confirmation captured with the conversation revision.
#[derive(Clone)]
struct GuiRewind {
    index: usize,
    expected_revision: String,
    preview: String,
}

impl AutomataGui {
    /// Build the GUI around a loopback backend.
    #[must_use]
    pub fn new(client: BackendClient) -> Self {
        let mut snapshot = client.state().ok();
        let env_style = std::env::var("AUTOMATA_GUI_STYLE")
            .ok()
            .filter(|value| !value.is_empty());
        if let Some(snapshot) = snapshot.as_mut() {
            if env_style.is_none()
                && let Some(saved) = load_style_preference()
                && gui_style_choices(snapshot)
                    .iter()
                    .any(|(name, _)| name == &saved)
                && snapshot.get("style").and_then(Value::as_str) != Some(saved.as_str())
            {
                if let Ok(value) = client.action(&json!({"type": "set_style", "style": saved}))
                    && value.get("epoch").is_some()
                {
                    *snapshot = value;
                } else {
                    snapshot["style"] = json!(saved);
                    if let Some(theme) = gui_style_theme(&saved) {
                        snapshot["theme"] = json!(theme);
                    }
                }
            }
            apply_gui_env_overrides(snapshot);
        }
        let reduced_motion =
            std::env::var("AUTOMATA_REDUCED_MOTION").is_ok_and(|value| value == "1");
        let cell_session = snapshot
            .as_ref()
            .and_then(|value| value.get("session"))
            .and_then(|session| session.get("id"))
            .and_then(Value::as_str)
            .map(str::to_owned);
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
            rename_draft: String::new(),
            confirm_delete: false,
            queue_next_round: true,
            slash_index: 0,
            slash_dismissed: false,
            rewind_dialog: None,
            rewind_restore_workspace: false,
            goal_objective: String::new(),
            goal_evidence: String::new(),
            graph_filter: String::new(),
            search_query: String::new(),
            session_search_query: String::new(),
            session_search_retention_days: String::new(),
            session_filter: String::new(),
            subagent_filter: String::new(),
            subagent_selected: 0,
            attach_path: String::new(),
            attachments: Vec::new(),
            attachment_preview: None,
            attachments_open: false,
            retry_action: None,
            terminal_selected: initial_terminal_selection(),
            workspace_view: initial_workspace_view(),
            replay_review: None,
            reduced_motion,
            poll_backend: true,
            document_read_only: false,
            expanded_cells: std::collections::BTreeSet::new(),
            collapsed_cells: std::collections::BTreeSet::new(),
            cell_session,
        }
    }

    /// Build a UI from a snapshot without connecting to a backend (tests).
    #[must_use]
    pub fn from_snapshot(mut snapshot: Value) -> Self {
        apply_gui_env_overrides(&mut snapshot);
        let client = BackendClient::parse("http://127.0.0.1:9").expect("loopback URL");
        let mut app = Self::new(client);
        app.snapshot = Some(snapshot);
        app.sync_cell_session();
        app.error = None;
        app.retry_action = None;
        app.poll_backend = false;
        app
    }

    fn sync_cell_session(&mut self) {
        let next = self
            .snapshot
            .as_ref()
            .and_then(|value| value.get("session"))
            .and_then(|session| session.get("id"))
            .and_then(Value::as_str)
            .map(str::to_owned);
        if self.cell_session != next {
            self.expanded_cells.clear();
            self.collapsed_cells.clear();
            self.cell_session = next;
        }
    }

    fn cell_is_expanded(&self, key: &str, default_open: bool) -> bool {
        if self.expanded_cells.contains(key) {
            true
        } else if self.collapsed_cells.contains(key) {
            false
        } else {
            default_open
        }
    }

    fn toggle_cell(&mut self, key: &str, default_open: bool) {
        if self.cell_is_expanded(key, default_open) {
            self.expanded_cells.remove(key);
            self.collapsed_cells.insert(key.to_owned());
        } else {
            self.collapsed_cells.remove(key);
            self.expanded_cells.insert(key.to_owned());
        }
    }

    fn toggle_all_cells(&mut self, snapshot: &Value) {
        let states = gui_snapshot_cell_states(snapshot);
        if states.is_empty() {
            return;
        }
        let all_open = states
            .iter()
            .all(|(key, default_open)| self.cell_is_expanded(key, *default_open));
        for (key, _) in states {
            if all_open {
                self.expanded_cells.remove(&key);
                self.collapsed_cells.insert(key);
            } else {
                self.collapsed_cells.remove(&key);
                self.expanded_cells.insert(key);
            }
        }
    }

    fn refresh(&mut self) {
        match self.client.state() {
            Ok(mut snapshot) => {
                apply_gui_env_overrides(&mut snapshot);
                self.snapshot = Some(snapshot);
                self.sync_cell_session();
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
                    self.sync_cell_session();
                    self.error = None;
                    self.notice = None;
                    if matches!(
                        action.get("type").and_then(Value::as_str),
                        Some("submit" | "plugin_command")
                    ) {
                        self.draft.clear();
                    }
                    self.apply_plugin_effects(&effects);
                    self.retry_action = None;
                } else if let Some(error) = value.get("error").and_then(Value::as_str) {
                    self.error = Some(error.to_owned());
                    self.retry_action = Some(action);
                }
            }
            Err(error) => {
                self.error = Some(error.to_string());
                self.retry_action = Some(action);
            }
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
                    if let Some(name) = effect.get("style").and_then(Value::as_str) {
                        save_style_preference(name);
                    }
                    if let (Some(name), Some(snapshot)) = (
                        effect.get("style").and_then(Value::as_str),
                        self.snapshot.as_mut(),
                    ) {
                        snapshot["style"] = json!(name);
                        if let Some(theme) = gui_style_theme(name) {
                            snapshot["theme"] = json!(theme);
                        }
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

    fn run_gui_slash_action(
        &mut self,
        ctx: Option<&egui::Context>,
        action: &str,
        args: &str,
    ) -> bool {
        match action {
            "new_session" => {
                self.act(json!({"type": "new_session"}));
                true
            }
            "search" => {
                if let Some(ctx) = ctx {
                    ctx.memory_mut(|memory| memory.request_focus(egui::Id::unique("gui-search")));
                } else {
                    self.notice = Some(String::from("Use Ctrl+F to search the transcript"));
                }
                true
            }
            "help" => {
                self.help_open = true;
                true
            }
            "harness_pause" => {
                self.act(json!({"type": "harness_pause"}));
                true
            }
            "harness_resume" => {
                self.act(json!({"type": "harness_resume"}));
                true
            }
            "stop" => {
                self.act(json!({"type": "cancel"}));
                true
            }
            "queue_clear" => {
                self.act(json!({"type": "queue_clear"}));
                true
            }
            "undo_rewind" => {
                self.act(json!({"type": "rewind_undo"}));
                true
            }
            "goal" => {
                let argument = args.trim();
                let mut request = match argument {
                    "" | "status" => json!({"type": "goal_action", "action": "get"}),
                    "pause" => json!({"type": "goal_action", "action": "pause"}),
                    "resume" => json!({"type": "goal_action", "action": "resume"}),
                    "clear" => json!({"type": "goal_action", "action": "clear"}),
                    other => {
                        let mut tokens = None;
                        let mut turns = None;
                        let mut words = Vec::new();
                        let mut index = 0;
                        let parts: Vec<&str> = other.split_whitespace().collect();
                        while index < parts.len() {
                            match parts[index] {
                                "--tokens" if index + 1 < parts.len() => {
                                    tokens = parts[index + 1].parse::<u64>().ok();
                                    index += 2;
                                }
                                "--turns" if index + 1 < parts.len() => {
                                    turns = parts[index + 1].parse::<u32>().ok();
                                    index += 2;
                                }
                                word => {
                                    words.push(word);
                                    index += 1;
                                }
                            }
                        }
                        let objective = words.join(" ");
                        if objective.is_empty() {
                            self.error = Some(String::from("a goal objective is required"));
                            return false;
                        }
                        let mut request = json!({
                            "type": "goal_action", "action": "set", "objective": objective
                        });
                        if let Some(tokens) = tokens {
                            request["tokens"] = json!(tokens);
                        }
                        if let Some(turns) = turns {
                            request["turns"] = json!(turns);
                        }
                        request
                    }
                };
                if !request.get("action").is_some_and(Value::is_string) {
                    request["action"] = json!("get");
                }
                self.act(request);
                true
            }
            _ => false,
        }
    }

    fn run_gui_slash_entry(
        &mut self,
        ctx: Option<&egui::Context>,
        snapshot: &Value,
        entry: &automata_ui::slash::SlashEntry,
        args: &str,
    ) -> bool {
        if let Some(id) = &entry.plugin_id {
            let context = if args.is_empty() {
                json!({})
            } else {
                json!({"args": args})
            };
            self.act(json!({"type": "plugin_command", "id": id, "context": context}));
            return true;
        }
        if let Some(action) = entry.action {
            return self.run_gui_slash_action(ctx, action, args);
        }
        let _ = snapshot;
        false
    }

    fn submit_draft(&mut self, ctx: Option<&egui::Context>) {
        let Some(snapshot) = self.snapshot.clone() else {
            return;
        };
        let prompt = self.draft.trim().to_owned();
        if prompt.is_empty() {
            return;
        }
        if let Some((token, args)) = automata_ui::slash::split_input(&prompt) {
            if let Some(command) =
                automata_ui::slash::find_builtin(automata_ui::slash::SlashSurface::Gui, token)
            {
                let entry = automata_ui::slash::SlashEntry {
                    name: command.name.to_owned(),
                    aliases: command
                        .aliases
                        .iter()
                        .map(|alias| (*alias).to_owned())
                        .collect(),
                    description: command.description.to_owned(),
                    arguments: command.arguments.map(str::to_owned),
                    action: Some(command.action),
                    plugin_id: None,
                };
                if self.run_gui_slash_entry(ctx, &snapshot, &entry, args) {
                    self.draft.clear();
                    self.slash_index = 0;
                    self.slash_dismissed = false;
                    return;
                }
            }
            let plugin = snapshot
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
                        (slash_ok && command.get("slash").and_then(Value::as_str) == Some(token))
                            .then(|| command.get("id").and_then(Value::as_str).map(str::to_owned))
                            .flatten()
                    })
                });
            if let Some(id) = plugin {
                let context = if args.is_empty() {
                    json!({})
                } else {
                    json!({"args": args})
                };
                self.act(json!({"type": "plugin_command", "id": id, "context": context}));
                self.draft.clear();
                self.slash_index = 0;
                self.slash_dismissed = false;
                return;
            }
        }
        let mode = if self.queue_next_round {
            "next_round"
        } else {
            "queue"
        };
        self.act(json!({"type": "submit", "text": prompt, "mode": mode}));
    }

    fn request_rewind(&mut self, index: usize, preview: String) {
        match self.client.action(&json!({"type": "rewind_revision"})) {
            Ok(value) => {
                if let Some(revision) = value.get("revision").and_then(Value::as_str) {
                    self.rewind_dialog = Some(GuiRewind {
                        index,
                        expected_revision: revision.to_owned(),
                        preview,
                    });
                    self.rewind_restore_workspace = false;
                    self.error = None;
                } else {
                    self.error = Some(String::from(
                        "the backend returned no conversation revision for rewind",
                    ));
                }
            }
            Err(error) => self.error = Some(error.to_string()),
        }
    }

    fn take_queued(&mut self) {
        match self.client.action(&json!({"type": "queue_take"})) {
            Ok(value) => {
                if value.get("epoch").is_some() {
                    self.snapshot = Some(value.clone());
                    self.sync_cell_session();
                    self.error = None;
                }
                if let Some(text) = value
                    .get("taken")
                    .and_then(|taken| taken.get("text"))
                    .and_then(Value::as_str)
                {
                    self.draft = text.to_owned();
                    self.error = None;
                } else {
                    self.error = Some(String::from("no queued prompt to take"));
                }
            }
            Err(error) => self.error = Some(error.to_string()),
        }
    }

    fn upload_attachment_path(&mut self) {
        let raw = self.attach_path.trim().to_owned();
        if raw.is_empty() {
            self.error = Some(String::from("an attachment path is required"));
            return;
        }
        let path = std::path::Path::new(&raw);
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("attachment")
            .to_owned();
        match std::fs::metadata(path) {
            Ok(metadata) if metadata.is_file() && metadata.len() <= 25 * 1024 * 1024 => {}
            Ok(metadata) if metadata.is_file() => {
                self.error = Some(String::from("attachment exceeds the 25 MiB limit"));
                return;
            }
            Ok(_) => {
                self.error = Some(String::from("attachment path is not a file"));
                return;
            }
            Err(error) => {
                self.error = Some(format!("attachment read failed: {error}"));
                return;
            }
        }
        let bytes = match std::fs::read(path) {
            Ok(bytes) => bytes,
            Err(error) => {
                self.error = Some(format!("attachment read failed: {error}"));
                return;
            }
        };
        let encoded = gui_base64_encode(&bytes);
        match self.client.action(&json!({
            "type": "attachment_put",
            "name": name,
            "data": encoded,
        })) {
            Ok(value) => {
                if let Some(error) = value.get("error").and_then(Value::as_str) {
                    self.error = Some(error.to_owned());
                    return;
                }
                if let Some(attachment) = value.get("attachment").cloned() {
                    let id = text(&attachment, "id").to_owned();
                    let stored = text(&attachment, "name").to_owned();
                    if !id.is_empty() {
                        if !self.attachments.iter().any(|item| text(item, "id") == id) {
                            self.attachments.insert(0, attachment);
                        }
                        if !self.draft.contains(&format!("@attachment:{id}")) {
                            if !self.draft.is_empty() && !self.draft.ends_with(' ') {
                                self.draft.push(' ');
                            }
                            self.draft
                                .push_str(&format!("@attachment:{id} ({stored}) "));
                        }
                        self.attach_path.clear();
                        self.error = None;
                    }
                }
            }
            Err(error) => self.error = Some(error.to_string()),
        }
    }

    fn load_attachments(&mut self) {
        match self.client.action(&json!({"type": "attachment_list"})) {
            Ok(value) => {
                if let Some(items) = value.get("items").and_then(Value::as_array) {
                    self.attachments = items.clone();
                }
                self.attachments_open = true;
                self.error = None;
            }
            Err(error) => self.error = Some(error.to_string()),
        }
    }

    fn preview_attachment(&mut self, id: &str) {
        match self
            .client
            .action(&json!({"type": "attachment_get", "id": id}))
        {
            Ok(value) => {
                if let Some(error) = value.get("error").and_then(Value::as_str) {
                    self.error = Some(error.to_owned());
                    return;
                }
                let name = value
                    .get("attachment")
                    .and_then(|attachment| attachment.get("name"))
                    .and_then(Value::as_str)
                    .unwrap_or(id);
                let data = value.get("data").and_then(Value::as_str).unwrap_or("");
                let decoded = gui_base64_decode(data);
                self.attachment_preview = Some(gui_attachment_preview(name, &decoded));
                self.error = None;
            }
            Err(error) => self.error = Some(error.to_string()),
        }
    }

    fn apply_theme(&self, ctx: &egui::Context) {
        let style_name = self.snapshot.as_ref().map_or("loom", gui_style_name);
        let theme = self
            .snapshot
            .as_ref()
            .map_or_else(tokens::default_theme, gui_resolved_theme);
        let mode = if theme.dark {
            egui::Theme::Dark
        } else {
            egui::Theme::Light
        };
        ctx.set_theme(mode);
        ctx.set_visuals_of(mode, tokens::visuals(&theme));
        let animation = if self.reduced_motion { 0.0 } else { 0.1 };
        ctx.all_styles_mut(|style| {
            style.animation_time = animation;
            match style_name {
                "atrium" => {
                    style.spacing.item_spacing = egui::vec2(10.0, 10.0);
                    style.spacing.button_padding = egui::vec2(10.0, 5.0);
                    let radius = egui::CornerRadius::same(10);
                    style.visuals.window_corner_radius = radius;
                    style.visuals.menu_corner_radius = radius;
                    style.visuals.widgets.noninteractive.corner_radius = radius;
                    style.visuals.widgets.inactive.corner_radius = radius;
                    style.visuals.widgets.hovered.corner_radius = radius;
                    style.visuals.widgets.active.corner_radius = radius;
                    style.visuals.widgets.open.corner_radius = radius;
                }
                "foundry" => {
                    style.spacing.item_spacing = egui::vec2(5.0, 5.0);
                    style.spacing.button_padding = egui::vec2(6.0, 2.0);
                    let radius = egui::CornerRadius::same(2);
                    style.visuals.window_corner_radius = radius;
                    style.visuals.menu_corner_radius = radius;
                    style.visuals.widgets.noninteractive.corner_radius = radius;
                    style.visuals.widgets.inactive.corner_radius = radius;
                    style.visuals.widgets.hovered.corner_radius = radius;
                    style.visuals.widgets.active.corner_radius = radius;
                    style.visuals.widgets.open.corner_radius = radius;
                }
                "nocturne" => {
                    style.spacing.item_spacing = egui::vec2(12.0, 10.0);
                    style.spacing.button_padding = egui::vec2(10.0, 5.0);
                    let radius = egui::CornerRadius::same(14);
                    style.visuals.window_corner_radius = radius;
                    style.visuals.menu_corner_radius = radius;
                    style.visuals.widgets.noninteractive.corner_radius = radius;
                    style.visuals.widgets.inactive.corner_radius = radius;
                    style.visuals.widgets.hovered.corner_radius = radius;
                    style.visuals.widgets.active.corner_radius = radius;
                    style.visuals.widgets.open.corner_radius = radius;
                }
                "pulse" => {
                    style.spacing.item_spacing = egui::vec2(8.0, 7.0);
                    style.spacing.button_padding = egui::vec2(8.0, 4.0);
                    let radius = egui::CornerRadius::same(9);
                    style.visuals.window_corner_radius = radius;
                    style.visuals.menu_corner_radius = radius;
                    style.visuals.widgets.noninteractive.corner_radius = radius;
                    style.visuals.widgets.inactive.corner_radius = radius;
                    style.visuals.widgets.hovered.corner_radius = radius;
                    style.visuals.widgets.active.corner_radius = radius;
                    style.visuals.widgets.open.corner_radius = radius;
                }
                _ => {}
            }
        });
    }
}

fn gui_base64_encode(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = chunk.get(1).copied().map_or(0, u32::from);
        let b2 = chunk.get(2).copied().map_or(0, u32::from);
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3f) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((triple >> 6) & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(triple & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

fn gui_base64_decode(input: &str) -> Vec<u8> {
    let mut out = Vec::new();
    let mut buffer = 0u32;
    let mut bits = 0u32;
    for byte in input.bytes() {
        let value = match byte {
            b'A'..=b'Z' => u32::from(byte - b'A'),
            b'a'..=b'z' => u32::from(byte - b'a' + 26),
            b'0'..=b'9' => u32::from(byte - b'0' + 52),
            b'+' => 62,
            b'/' => 63,
            b'=' => break,
            b' ' | b'\n' | b'\r' | b'\t' => continue,
            _ => return out,
        };
        buffer = (buffer << 6) | value;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buffer >> bits) & 0xff) as u8);
        }
    }
    out
}

fn gui_attachment_preview(name: &str, bytes: &[u8]) -> String {
    let mut out = format!("{name} ({} bytes)\n", bytes.len());
    let preview = &bytes[..bytes.len().min(65536)];
    if let Ok(text) = std::str::from_utf8(preview) {
        for (index, line) in text.lines().take(200).enumerate() {
            if index > 0 {
                out.push('\n');
            }
            out.push_str(line);
        }
        if text.lines().count() > 200 || bytes.len() > preview.len() {
            out.push_str("\n... preview truncated");
        }
    } else {
        for (index, chunk) in preview.chunks(16).take(32).enumerate() {
            if index > 0 {
                out.push('\n');
            }
            for byte in chunk {
                out.push_str(&format!("{byte:02x} "));
            }
        }
        out.push_str("\n... binary preview");
    }
    out
}

fn gui_draft_attachment_ids(draft: &str) -> Vec<String> {
    let mut ids = Vec::new();
    for part in draft.split("@attachment:").skip(1) {
        let id: String = part
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
            .collect();
        if !id.is_empty() && !ids.contains(&id) {
            ids.push(id);
        }
    }
    ids
}

fn gui_remove_attachment_mention(draft: &str, id: &str) -> String {
    let marker = format!("@attachment:{id}");
    let Some(start) = draft.find(&marker) else {
        return draft.to_owned();
    };
    let rest = &draft[start + marker.len()..];
    let end = rest
        .find(')')
        .map(|offset| start + marker.len() + offset + 1)
        .unwrap_or(start + marker.len());
    let mut next = format!("{}{}", &draft[..start], &draft[end..]);
    next = next.trim_end().to_owned();
    if !next.is_empty() {
        next.push(' ');
    }
    next
}

fn gui_block_matches(block: &Value, query_lower: &str) -> bool {
    if query_lower.is_empty() {
        return true;
    }
    let mut haystack = String::new();
    for key in [
        "text",
        "title",
        "summary",
        "prose",
        "code",
        "stdout",
        "result",
        "traceback",
        "ask",
        "resource",
        "id",
    ] {
        haystack.push_str(text(block, key));
        haystack.push(' ');
    }
    for key in [
        "annotations",
        "labels",
        "options",
        "questions",
        "suggestions",
    ] {
        if let Some(items) = block.get(key).and_then(Value::as_array) {
            for item in items {
                if let Some(value) = item.as_str() {
                    haystack.push_str(value);
                    haystack.push(' ');
                }
            }
        }
    }
    haystack.to_lowercase().contains(query_lower)
}

fn gui_block_preview(block: &Value) -> String {
    for key in ["text", "summary", "prose", "code", "ask", "title"] {
        let value = text(block, key).trim();
        if !value.is_empty() {
            return value.chars().take(140).collect();
        }
    }
    text(block, "id").to_owned()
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

fn show_cell_text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => String::from("-"),
        other => other.to_string(),
    }
}

fn gui_sanitize_text(input: &str, max_chars: usize) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\u{1b}' {
            if chars.peek() == Some(&'[') {
                chars.next();
                for next in chars.by_ref() {
                    if ('@'..='~').contains(&next) {
                        break;
                    }
                }
            }
            continue;
        }
        if ch == '\n' || ch == '\t' || ch == '\r' {
            out.push(ch);
        } else if ch.is_control() {
            out.push('\u{b7}');
        } else {
            out.push(ch);
        }
    }
    if out.chars().count() <= max_chars {
        out
    } else {
        out.chars()
            .take(max_chars.saturating_sub(14))
            .collect::<String>()
            + "… [truncated]"
    }
}

const MAX_GUI_TERMINAL_EVENTS: usize = 512;
const MAX_GUI_REPLAY_EVENTS: usize = 64;

/// Whether a snapshot is a read-only observer projection.
#[must_use]
pub fn gui_observer_active(snapshot: &Value) -> bool {
    snapshot
        .get("read_only")
        .and_then(Value::as_bool)
        .unwrap_or(false)
        || snapshot
            .get("observer")
            .and_then(Value::as_bool)
            .unwrap_or(false)
}

fn gui_terminal_list(snapshot: &Value) -> Vec<Value> {
    snapshot
        .get("terminals")
        .and_then(Value::as_array)
        .or_else(|| {
            snapshot
                .get("terminal_snapshot")
                .and_then(|value| value.get("terminals"))
                .and_then(Value::as_array)
        })
        .cloned()
        .unwrap_or_default()
}

fn gui_ordered_terminals(snapshot: &Value) -> Vec<Value> {
    let mut terminals = gui_terminal_list(snapshot);
    terminals.sort_by_key(|terminal| {
        let id = terminal.get("id").and_then(Value::as_str).unwrap_or("main");
        (id != "main", id.to_owned())
    });
    terminals
}

fn gui_event_fallback(event: &Value) -> String {
    let kind = event
        .get("kind")
        .and_then(Value::as_str)
        .unwrap_or("unknown");
    let payload = event.get("payload").cloned().unwrap_or(Value::Null);
    let text = payload
        .get("text")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .or_else(|| {
            payload
                .get("summary")
                .and_then(Value::as_str)
                .map(str::to_owned)
        })
        .or_else(|| {
            payload
                .get("diff")
                .and_then(Value::as_str)
                .map(str::to_owned)
        });
    if matches!(
        kind,
        "run_started" | "output_delta" | "semantic_cell" | "run_finished" | "terminal_state"
    ) {
        if let Some(text) = text {
            return gui_sanitize_text(&text, 4096);
        }
    } else if let Some(text) = text {
        return format!("[{kind}] {}", gui_sanitize_text(&text, 512));
    }
    match kind {
        "run_finished" => format!(
            "[run finished: {}]",
            payload
                .get("run_state")
                .and_then(Value::as_str)
                .unwrap_or("done")
        ),
        "terminal_state" => format!(
            "[terminal {}]",
            payload
                .get("state")
                .and_then(Value::as_str)
                .unwrap_or("updated")
        ),
        other => format!("[{other}] {}", gui_sanitize_text(&payload.to_string(), 512)),
    }
}

fn gui_terminal_tools_executed(terminal: &Value) -> Vec<String> {
    let mut tools: Vec<String> = Vec::new();
    if let Some(items) = terminal.get("tools_executed").and_then(Value::as_array) {
        for item in items {
            if let Some(name) = item.as_str() {
                let name = gui_sanitize_text(name.trim(), 96);
                if !name.is_empty() && !tools.contains(&name) && tools.len() < 32 {
                    tools.push(name);
                }
            }
        }
    }
    for event in terminal
        .get("events")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        if matches!(
            event.get("kind").and_then(Value::as_str),
            Some("tool_called" | "tool_executed")
        ) && let Some(name) = event
            .get("payload")
            .and_then(|payload| payload.get("tool"))
            .and_then(Value::as_str)
        {
            let name = gui_sanitize_text(name.trim(), 96);
            if !name.is_empty() && !tools.contains(&name) && tools.len() < 32 {
                tools.push(name);
            }
        }
    }
    tools
}

fn gui_terminal_tools_line(terminal: &Value) -> String {
    let tools = gui_terminal_tools_executed(terminal);
    if tools.is_empty() {
        return String::from("  REPL-Tools: none");
    }
    let shown = tools
        .iter()
        .take(16)
        .cloned()
        .collect::<Vec<_>>()
        .join(", ");
    if tools.len() > 16 {
        format!(
            "  REPL-Tools: {shown} (+{} more)",
            tools.len().saturating_sub(16)
        )
    } else {
        format!("  REPL-Tools: {shown}")
    }
}

fn gui_terminal_switcher_line(snapshot: &Value) -> Option<String> {
    let terminals = gui_terminal_list(snapshot);
    if terminals.is_empty() {
        return None;
    }
    let mut parts = Vec::new();
    for (index, terminal) in terminals.iter().enumerate() {
        let id = terminal.get("id").and_then(Value::as_str).unwrap_or("main");
        let state = terminal
            .get("state")
            .and_then(Value::as_str)
            .unwrap_or("idle");
        let unread = terminal.get("unread").and_then(Value::as_u64).unwrap_or(0);
        let marker = if index == 0 { "> " } else { "" };
        let mut part = format!("{marker}[{id}] {state}");
        if unread > 0 {
            part.push_str(&format!(" {unread} unread"));
        }
        parts.push(part);
    }
    Some(format!("TERMINALS  {}", parts.join("  ·  ")))
}

/// Deterministic transcript lines for the terminal view, optionally filtered to
/// one terminal id.
#[must_use]
pub fn terminal_transcript_lines(snapshot: &Value, selected: Option<&str>) -> Vec<String> {
    let terminals = gui_terminal_list(snapshot);
    if terminals.is_empty() {
        return Vec::new();
    }
    let observer = gui_observer_active(snapshot);
    let mut lines = Vec::new();
    if observer {
        lines.push(String::from(
            "OBSERVER · READ-ONLY · no input/run/terminate",
        ));
    }
    for terminal in &terminals {
        let id = terminal.get("id").and_then(Value::as_str).unwrap_or("main");
        if let Some(selected) = selected
            && selected != id
        {
            continue;
        }
        let purpose = terminal
            .get("purpose")
            .and_then(Value::as_str)
            .unwrap_or("python terminal");
        let state = terminal
            .get("state")
            .and_then(Value::as_str)
            .unwrap_or("idle");
        let unread = terminal.get("unread").and_then(Value::as_u64).unwrap_or(0);
        let read_only = observer
            || terminal
                .get("read_only")
                .and_then(Value::as_bool)
                .unwrap_or(false);
        let mut header = format!("[{id}] {purpose} · {state}");
        if unread > 0 {
            header.push_str(&format!(" · {unread} unread"));
        }
        if read_only {
            header.push_str(" · READ-ONLY");
        }
        lines.push(header);
        lines.push(gui_terminal_tools_line(terminal));
        if let Some(events) = terminal.get("events").and_then(Value::as_array) {
            let start = if events.len() > MAX_GUI_TERMINAL_EVENTS {
                let cutoff = events.len() - MAX_GUI_TERMINAL_EVENTS;
                events[cutoff..]
                    .iter()
                    .position(|event| {
                        event.get("kind").and_then(Value::as_str) == Some("run_started")
                    })
                    .map_or(cutoff, |offset| cutoff + offset)
            } else {
                0
            };
            if start > 0 {
                lines.push(format!(
                    "  {start} earlier event(s) omitted; bounded transcript rendering"
                ));
            }
            for event in &events[start..] {
                let kind = event
                    .get("kind")
                    .and_then(Value::as_str)
                    .unwrap_or("unknown");
                let payload = event.get("payload").cloned().unwrap_or(Value::Null);
                match kind {
                    "run_started" => {
                        let run_id = payload
                            .get("run_id")
                            .and_then(Value::as_str)
                            .unwrap_or("run");
                        lines.push(format!("  ── run {run_id} ──"));
                        let code = gui_sanitize_text(
                            payload.get("text").and_then(Value::as_str).unwrap_or(""),
                            4096,
                        );
                        for line in code.lines() {
                            lines.push(format!("  > {line}"));
                        }
                    }
                    "output_delta" => {
                        let text = gui_sanitize_text(
                            payload.get("text").and_then(Value::as_str).unwrap_or(""),
                            8192,
                        );
                        for line in text.lines() {
                            lines.push(format!("  {line}"));
                        }
                    }
                    "semantic_cell" => {
                        let cell = payload
                            .get("cell")
                            .and_then(Value::as_str)
                            .unwrap_or("semantic");
                        match cell {
                            "diff" => {
                                let path =
                                    payload.get("path").and_then(Value::as_str).unwrap_or("");
                                let summary = payload
                                    .get("summary")
                                    .and_then(Value::as_str)
                                    .unwrap_or("diff");
                                lines.push(format!(
                                    "  diff {path} · {}",
                                    gui_sanitize_text(summary, 120)
                                ));
                                let diff = gui_sanitize_text(
                                    payload.get("diff").and_then(Value::as_str).unwrap_or(""),
                                    8192,
                                );
                                for line in diff.lines() {
                                    lines.push(format!("  {line}"));
                                }
                            }
                            "table" => {
                                let columns: Vec<String> = payload
                                    .get("columns")
                                    .and_then(Value::as_array)
                                    .map(|items| {
                                        items
                                            .iter()
                                            .take(16)
                                            .map(|item| gui_sanitize_text(&item.to_string(), 64))
                                            .collect()
                                    })
                                    .unwrap_or_default();
                                lines.push(format!("  table · {}", columns.join(" │ ")));
                                if let Some(rows) = payload.get("rows").and_then(Value::as_array) {
                                    for row in rows.iter().take(32) {
                                        if let Some(cells) = row.as_array() {
                                            let text = cells
                                                .iter()
                                                .take(16)
                                                .map(|cell| {
                                                    gui_sanitize_text(&cell.to_string(), 64)
                                                })
                                                .collect::<Vec<_>>()
                                                .join(" │ ");
                                            lines.push(format!("  {text}"));
                                        }
                                    }
                                }
                            }
                            "markdown" => {
                                let text = gui_sanitize_text(
                                    payload.get("text").and_then(Value::as_str).unwrap_or(""),
                                    4096,
                                );
                                for line in text.lines() {
                                    lines.push(format!("  {line}"));
                                }
                            }
                            _ => {
                                lines.push(format!(
                                    "  [{cell}] {}",
                                    gui_sanitize_text(&payload.to_string(), 512)
                                ));
                            }
                        }
                    }
                    "run_finished" => {
                        let state = payload
                            .get("run_state")
                            .and_then(Value::as_str)
                            .unwrap_or("done");
                        lines.push(format!("  run finished · {state}"));
                        if let Some(exception) = payload
                            .get("exception")
                            .and_then(Value::as_str)
                            .filter(|value| !value.is_empty())
                        {
                            for line in gui_sanitize_text(exception, 4096).lines() {
                                lines.push(format!("  {line}"));
                            }
                        }
                    }
                    _ => {
                        lines.push(format!("  {}", gui_event_fallback(event)));
                    }
                }
            }
        }
        lines.push(String::new());
    }
    lines
}

#[derive(Debug, Clone)]
struct GuiReplayRun {
    terminal_id: String,
    run_id: String,
    state: String,
    generations: Vec<String>,
    cell_index: Option<usize>,
    events: Vec<Value>,
}

impl GuiReplayRun {
    fn changed(&self) -> bool {
        self.generations.len() > 1
    }

    fn generation_label(&self) -> String {
        self.generations.join(", ")
    }

    fn head_line(&self) -> String {
        format!(
            "  {} · {} · {} · generation {}{} · {} events",
            self.run_id,
            self.terminal_id,
            self.state,
            self.generation_label(),
            if self.changed() {
                " (changed generation components)"
            } else {
                ""
            },
            self.events.len()
        )
    }

    fn event_line(event: &Value) -> String {
        let seq = event.get("seq").and_then(Value::as_u64).unwrap_or(0);
        let kind = event
            .get("kind")
            .and_then(Value::as_str)
            .unwrap_or("unknown");
        let cursor = event.get("cursor").and_then(Value::as_str).unwrap_or("c0");
        let generation = event
            .get("payload")
            .and_then(|payload| payload.get("generation"))
            .and_then(Value::as_str)
            .unwrap_or("snapshot");
        format!(
            "    {seq} {kind} {cursor} [{generation}] {}",
            gui_event_fallback(event)
        )
    }
}

fn gui_replay_runs(snapshot: &Value) -> Vec<GuiReplayRun> {
    let revision = snapshot
        .get("revision")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let mut runs = Vec::new();
    for terminal in gui_terminal_list(snapshot) {
        let terminal_id = terminal
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or("main")
            .to_owned();
        let Some(events) = terminal.get("events").and_then(Value::as_array) else {
            continue;
        };
        let mut order: Vec<String> = Vec::new();
        let mut grouped: std::collections::BTreeMap<String, Vec<Value>> =
            std::collections::BTreeMap::new();
        for event in events {
            if let Some(run_id) = event.get("run_id").and_then(Value::as_str) {
                if !grouped.contains_key(run_id) {
                    order.push(run_id.to_owned());
                }
                grouped
                    .entry(run_id.to_owned())
                    .or_default()
                    .push(event.clone());
            }
        }
        for run_id in order {
            let Some(run_events) = grouped.get(&run_id) else {
                continue;
            };
            let state = run_events
                .iter()
                .rev()
                .find_map(|event| {
                    (event.get("kind").and_then(Value::as_str) == Some("run_finished"))
                        .then(|| {
                            event
                                .get("payload")
                                .and_then(|payload| payload.get("run_state"))
                                .and_then(Value::as_str)
                        })
                        .flatten()
                })
                .or_else(|| {
                    run_events.iter().find_map(|event| {
                        (event.get("kind").and_then(Value::as_str) == Some("run_started"))
                            .then(|| {
                                event
                                    .get("payload")
                                    .and_then(|payload| payload.get("state"))
                                    .and_then(Value::as_str)
                            })
                            .flatten()
                    })
                })
                .unwrap_or("running")
                .to_owned();
            let cell_index = run_events.iter().find_map(|event| {
                event
                    .get("payload")
                    .and_then(|payload| payload.get("cell_index"))
                    .and_then(Value::as_u64)
                    .and_then(|index| usize::try_from(index).ok())
            });
            let mut generations: Vec<String> = Vec::new();
            for event in run_events {
                let generation = event
                    .get("payload")
                    .and_then(|payload| payload.get("generation"))
                    .and_then(Value::as_str)
                    .map(str::to_owned)
                    .unwrap_or_else(|| format!("snapshot-rev-{revision}"));
                if !generations.contains(&generation) {
                    generations.push(generation);
                }
            }
            runs.push(GuiReplayRun {
                terminal_id: terminal_id.clone(),
                run_id,
                state,
                generations,
                cell_index,
                events: run_events.clone(),
            });
        }
    }
    runs
}

/// Deterministic replay/journal lines for the GUI terminal view.
#[must_use]
pub fn replay_journal_lines(snapshot: &Value) -> Vec<String> {
    let runs = gui_replay_runs(snapshot);
    if runs.is_empty() {
        return Vec::new();
    }
    let observer = gui_observer_active(snapshot);
    let mut lines = vec![String::from(if observer {
        "REPLAY & JOURNAL · READ-ONLY · recorded replay exact · fork disabled · live re-execution can diverge"
    } else {
        "REPLAY & JOURNAL · recorded replay exact · fork branches session · live re-execution can diverge"
    })];
    for run in &runs {
        lines.push(run.head_line());
        let omitted = run.events.len().saturating_sub(MAX_GUI_REPLAY_EVENTS);
        if omitted > 0 {
            lines.push(format!(
                "    {omitted} earlier event(s) omitted (bounded journal)"
            ));
        }
        for event in &run.events[omitted..] {
            lines.push(GuiReplayRun::event_line(event));
        }
    }
    lines
}

/// Build deterministic terminal-view lines shared by the GUI renderer and tests.
#[must_use]
pub fn terminal_view_lines(snapshot: &Value) -> Vec<String> {
    let mut lines = Vec::new();
    if let Some(switcher) = gui_terminal_switcher_line(snapshot) {
        lines.push(switcher);
    }
    lines.extend(terminal_transcript_lines(snapshot, None));
    lines.extend(replay_journal_lines(snapshot));
    lines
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
        if self.poll_backend && self.last_poll.elapsed() >= Duration::from_millis(250) {
            self.refresh();
            self.last_poll = Instant::now();
        }
        ctx.request_repaint_after(Duration::from_millis(120));
        let escaped = ctx.input(|input| input.key_pressed(egui::Key::Escape));
        if escaped {
            if self.rewind_dialog.is_some() {
                self.rewind_dialog = None;
            } else if self.attachments_open {
                self.attachments_open = false;
            } else if self.attachment_preview.is_some() {
                self.attachment_preview = None;
            } else if self.confirm_delete {
                self.confirm_delete = false;
            } else if self.palette_open {
                self.palette_open = false;
            } else if self.help_open {
                self.help_open = false;
            } else if self.artifact.is_some() {
                self.artifact = None;
            }
        }
        let search_key =
            ctx.input(|input| input.modifiers.command && input.key_pressed(egui::Key::F));
        if search_key {
            ctx.memory_mut(|memory| memory.request_focus(egui::Id::unique("gui-search")));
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
        let paused = snapshot
            .get("paused")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let theme = gui_resolved_theme(&snapshot);
        let observer = gui_observer_active(&snapshot);
        self.document_read_only = observer;
        let (mut label, mut colour) = tokens::status_label(&theme, status);
        if paused {
            label = "Paused";
            colour = tokens::colour(&theme, "accent");
        }
        let style_name = gui_style_name(&snapshot);
        let show_sidebar = self.sidebar_open && style_name != "nocturne";
        let show_inspector = self.inspector_open
            && style_name != "nocturne"
            && style_name != "atrium"
            && style_name != "pulse";
        let topbar_h = match style_name {
            "atrium" => 52.0,
            "foundry" => 40.0,
            "nocturne" => 56.0,
            "pulse" => 46.0,
            _ => 48.0,
        };

        egui::Panel::top("topbar")
            .exact_size(topbar_h)
            .show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    if show_sidebar
                        && ui
                            .button("Sessions")
                            .on_hover_text("Toggle sessions")
                            .clicked()
                    {
                        self.sidebar_open = !self.sidebar_open;
                    }
                    if style_name == "pulse" {
                        ui.label(
                            RichText::new("\u{03bb}")
                                .monospace()
                                .strong()
                                .color(tokens::colour(&theme, "accent")),
                        );
                    }
                    ui.label(RichText::new("automata / harness").monospace().strong());
                    ui.separator();
                    ui.label(RichText::new(title).strong());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if show_inspector && ui.button("Inspector").clicked() {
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
                        let choices = gui_style_choices(&snapshot);
                        let current_label = choices
                            .iter()
                            .find(|(value, _)| value == &current)
                            .map_or_else(|| current.clone(), |(_, label)| label.clone());
                        egui::ComboBox::new("style-picker", "Style")
                            .selected_text(current_label)
                            .show_ui(ui, |ui| {
                                for (value, label) in choices {
                                    if ui
                                        .selectable_value(&mut current, value.clone(), label)
                                        .clicked()
                                    {
                                        save_style_preference(&value);
                                        self.act(
                                        serde_json::json!({"type": "set_style", "style": value}),
                                    );
                                    }
                                }
                            });
                        let current_theme = gui_resolved_theme(&snapshot);
                        let catalog = automata_ui::ThemeCatalog::bundled();
                        let themes = catalog.themes();
                        let next_theme = themes
                            .iter()
                            .position(|item| item.name == current_theme.name)
                            .map_or(0, |index| (index + 1) % themes.len());
                        if let Some(next) = themes.get(next_theme)
                            && ui
                                .button(format!("Theme: {}", current_theme.label))
                                .on_hover_text("Switch GUI theme")
                                .clicked()
                            && let Some(current) = self.snapshot.as_mut()
                        {
                            current["theme"] = json!(next.name);
                        }
                        ui.checkbox(&mut self.reduced_motion, "Reduce motion");
                        if !observer {
                            if status == "streaming" || status == "permission" {
                                if ui
                                    .button(
                                        RichText::new("Stop")
                                            .color(tokens::colour(&theme, "warning")),
                                    )
                                    .clicked()
                                {
                                    self.act(serde_json::json!({"type": "cancel"}));
                                }
                            }
                            if ui
                                .button(if paused { "Resume" } else { "Pause" })
                                .on_hover_text("Pause or resume the harness")
                                .clicked()
                            {
                                self.act(if paused {
                                    serde_json::json!({"type": "harness_resume"})
                                } else {
                                    serde_json::json!({"type": "harness_pause"})
                                });
                            }
                        } else {
                            ui.label(
                                RichText::new("Read-only observer")
                                    .color(tokens::colour(&theme, "focus"))
                                    .strong(),
                            );
                        }
                        ui.label(RichText::new(label).color(colour).strong());
                    });
                });
            });

        if show_sidebar {
            let sidebar_w = match style_name {
                "atrium" => 252.0,
                "foundry" => 224.0,
                "pulse" => 226.0,
                _ => 240.0,
            };
            egui::Panel::left("sessions")
                .default_size(sidebar_w)
                .resizable(false)
                .show(ui, |ui| {
                    ui.heading(RichText::new("automata").monospace());
                    ui.label(RichText::new("automata-workspace").small());
                    if !observer && ui.button("+ New session").clicked() {
                        self.act(serde_json::json!({"type": "new_session"}));
                    }
                    ui.separator();
                    if style_name == "pulse" {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.session_filter)
                                .id(egui::Id::unique("gui-session-filter"))
                                .hint_text("Filter sessions")
                                .desired_width(f32::INFINITY),
                        );
                    }
                    let needle = self.session_filter.trim().to_lowercase();
                    let sessions = snapshot
                        .get("sessions")
                        .and_then(Value::as_array)
                        .cloned()
                        .unwrap_or_default();
                    let visible_count = sessions
                        .iter()
                        .filter(|item| {
                            needle.is_empty()
                                || text(item, "title").to_lowercase().contains(&needle)
                                || text(item, "id").to_lowercase().contains(&needle)
                                || text(item, "branch").to_lowercase().contains(&needle)
                        })
                        .count();
                    ui.label(
                        RichText::new(if needle.is_empty() {
                            String::from("SESSIONS")
                        } else {
                            format!("SESSIONS {visible_count}/{}", sessions.len())
                        })
                        .small()
                        .weak(),
                    );
                    if visible_count == 0 {
                        ui.label(RichText::new("No sessions match.").small().weak());
                    }
                    for item in sessions.iter().filter(|item| {
                        needle.is_empty()
                            || text(item, "title").to_lowercase().contains(&needle)
                            || text(item, "id").to_lowercase().contains(&needle)
                            || text(item, "branch").to_lowercase().contains(&needle)
                    }) {
                        let active = item.get("active").and_then(Value::as_bool).unwrap_or(false);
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
                            self.act(serde_json::json!({"type": "select_session", "session": id}));
                        }
                    }
                    let terminals = gui_ordered_terminals(&snapshot);
                    if !terminals.is_empty() {
                        ui.separator();
                        ui.label(RichText::new("TERMINALS").small().weak());
                        let active_view = self.workspace_view == "terminals";
                        for terminal in &terminals {
                            let id = terminal.get("id").and_then(Value::as_str).unwrap_or("main");
                            let state = terminal
                                .get("state")
                                .and_then(Value::as_str)
                                .unwrap_or("idle");
                            let unread =
                                terminal.get("unread").and_then(Value::as_u64).unwrap_or(0);
                            let mut label = format!("{id} | {state}");
                            if unread > 0 {
                                label.push_str(&format!(" | {unread}"));
                            }
                            let selected =
                                active_view && self.terminal_selected.as_deref() == Some(id);
                            if ui.selectable_label(selected, label).clicked() {
                                self.workspace_view = String::from("terminals");
                                self.terminal_selected = Some(id.to_owned());
                            }
                        }
                    }
                    if !observer {
                        ui.separator();
                        ui.label(RichText::new("SESSION ACTIONS").small().weak());
                        ui.add(
                            egui::TextEdit::singleline(&mut self.rename_draft)
                                .id(egui::Id::unique("gui-rename"))
                                .hint_text("Rename active session"),
                        );
                        if ui
                            .add_enabled(
                                !self.rename_draft.trim().is_empty(),
                                egui::Button::new("Rename"),
                            )
                            .clicked()
                        {
                            let title = self.rename_draft.trim().to_owned();
                            let session = snapshot
                                .get("session")
                                .and_then(|session| session.get("id"))
                                .and_then(Value::as_str)
                                .unwrap_or("")
                                .to_owned();
                            if !session.is_empty() {
                                self.act(json!({
                                    "type": "rename_session", "session": session, "title": title
                                }));
                                self.rename_draft.clear();
                            }
                        }
                        if ui.button("Delete session").clicked() {
                            self.confirm_delete = true;
                        }
                        if self.confirm_delete {
                            ui.label(RichText::new("Delete this session and transcript?").small());
                            ui.horizontal(|ui| {
                                if ui.button("Confirm delete").clicked() {
                                    let session = snapshot
                                        .get("session")
                                        .and_then(|session| session.get("id"))
                                        .and_then(Value::as_str)
                                        .unwrap_or("")
                                        .to_owned();
                                    if !session.is_empty() {
                                        self.act(json!({
                                            "type": "delete_session", "session": session
                                        }));
                                    }
                                    self.confirm_delete = false;
                                }
                                if ui.button("Cancel").clicked() {
                                    self.confirm_delete = false;
                                }
                            });
                        }
                    } else {
                        ui.separator();
                        ui.label(
                            RichText::new("Read-only observer: session actions disabled")
                                .small()
                                .weak(),
                        );
                    }
                    ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                        let context = snapshot.get("context").cloned().unwrap_or(Value::Null);
                        let percent = context.get("percent").and_then(Value::as_u64).unwrap_or(0);
                        ui.label(RichText::new(format!("Context {percent}%")).monospace());
                        ui.label(RichText::new("Rust web backend").small().weak());
                    });
                });
        }

        if show_inspector {
            let inspector_w = if style_name == "foundry" {
                316.0
            } else {
                330.0
            };
            egui::Panel::right("inspector")
                .default_size(inspector_w)
                .resizable(false)
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        for (id, label) in [
                            ("context", "Context"),
                            ("repl", "REPL"),
                            ("run", "Run"),
                            ("goal", "Goal"),
                            ("graph", "Graph"),
                            ("plugins", "Plugins"),
                            ("registry", "Registry"),
                            ("memory", "Memory"),
                            ("automations", "Automations"),
                            ("notifications", "Notifications"),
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
                        "goal" => {
                            self.render_goal_panel_gui(ui, &snapshot);
                        }
                        "graph" => {
                            self.render_graph_panel_gui(ui, &snapshot);
                        }
                        "plugins" => {
                            ui.label(RichText::new("Automata UI plugins").small().weak());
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
                        "registry" => {
                            let data = snapshot
                                .get("plugin_registry")
                                .cloned()
                                .unwrap_or(Value::Null);
                            ui.label(RichText::new("Signed local plugin registry").small().weak());
                            if let Some(packages) = data
                                .pointer("/state/packages")
                                .and_then(Value::as_object)
                            {
                                for (name, package) in packages {
                                    let version = text(package, "version");
                                    let disabled = package
                                        .get("disabled")
                                        .and_then(Value::as_bool)
                                        .unwrap_or(false);
                                    ui.label(
                                        RichText::new(format!(
                                            "{name} | {version} | {}",
                                            if disabled { "disabled" } else { "enabled" }
                                        ))
                                        .strong(),
                                    );
                                    ui.horizontal(|ui| {
                                        if !disabled && ui.button("Update").clicked() {
                                            self.act(json!({
                                                "type": "plugin_registry_update",
                                                "package": name,
                                            }));
                                        }
                                        if ui
                                            .button(if disabled { "Enable" } else { "Disable" })
                                            .clicked()
                                        {
                                            self.act(json!({
                                                "type": if disabled {
                                                    "plugin_registry_enable"
                                                } else {
                                                    "plugin_registry_disable"
                                                },
                                                "package": name,
                                            }));
                                        }
                                        let has_history = package
                                            .get("history")
                                            .and_then(Value::as_array)
                                            .is_some_and(|history| !history.is_empty());
                                        if !disabled
                                            && has_history
                                            && ui.button("Rollback").clicked()
                                        {
                                            self.act(json!({
                                                "type": "plugin_registry_rollback",
                                                "package": name,
                                            }));
                                        }
                                    });
                                }
                            }
                            if let Some(packages) = data.get("packages").and_then(Value::as_array) {
                                for package in packages {
                                    let name = text(package, "name");
                                    if name.is_empty() {
                                        continue;
                                    }
                                    ui.label(RichText::new(name).strong());
                                    ui.label(
                                        RichText::new(text(package, "description")).small().weak(),
                                    );
                                    ui.horizontal(|ui| {
                                        if ui.button("Preview").clicked() {
                                            self.act(json!({
                                                "type": "plugin_registry_preview",
                                                "package": name,
                                            }));
                                        }
                                        if ui.button("Install").clicked() {
                                            self.act(json!({
                                                "type": "plugin_registry_install",
                                                "package": name,
                                            }));
                                        }
                                    });
                                }
                            }
                            if let Some(error) = data
                                .get("index_error")
                                .and_then(Value::as_str)
                                .or_else(|| data.get("state_error").and_then(Value::as_str))
                            {
                                ui.label(RichText::new(error).small().weak());
                            }
                        }
                        "memory" => {
                            let data = snapshot.get("memory").cloned().unwrap_or(Value::Null);
                            let enabled = data
                                .pointer("/policy/enabled")
                                .and_then(Value::as_bool)
                                .unwrap_or(false);
                            ui.label(
                                RichText::new(format!(
                                    "Persistent memory: {}",
                                    if enabled { "enabled" } else { "disabled" }
                                ))
                                .strong(),
                            );
                            ui.horizontal(|ui| {
                                if ui
                                    .button(if enabled { "Disable" } else { "Enable" })
                                    .clicked()
                                {
                                    self.act(json!({
                                        "type": "memory_configure",
                                        "enabled": !enabled,
                                    }));
                                }
                                if ui.button("Clear workspace").clicked() {
                                    self.act(json!({
                                        "type": "memory_clear",
                                        "scope": "workspace",
                                    }));
                                }
                                if ui.button("Rebuild search").clicked() {
                                    self.act(json!({"type": "session_search_rebuild"}));
                                }
                            });
                            if let Some(entries) = data
                                .pointer("/store/entries")
                                .and_then(Value::as_object)
                            {
                                ui.label(
                                    RichText::new(format!("{} stored entries", entries.len()))
                                        .small()
                                        .weak(),
                                );
                                for (id, entry) in entries {
                                    ui.label(
                                        RichText::new(format!(
                                            "{id} | {}",
                                            text(entry, "scope")
                                        ))
                                        .small(),
                                    );
                                }
                            }
                            if let Some(search) = snapshot.get("session_search") {
                                let documents = search
                                    .get("documents")
                                    .and_then(Value::as_u64)
                                    .unwrap_or(0);
                                ui.label(
                                    RichText::new(format!("Search index: {documents} documents"))
                                        .small()
                                        .weak(),
                                );
                            }
                            ui.separator();
                            ui.label(RichText::new("Search past sessions").small().weak());
                            ui.horizontal(|ui| {
                                let response = ui.add(
                                    egui::TextEdit::singleline(&mut self.session_search_query)
                                        .hint_text("query"),
                                );
                                let enter = response.lost_focus()
                                    && ui.input(|input| input.key_pressed(egui::Key::Enter));
                                if ui.button("Search").clicked() || enter {
                                    let query = self.session_search_query.trim().to_owned();
                                    if !query.is_empty() {
                                        let mut action = json!({
                                            "type": "session_search",
                                            "query": query,
                                        });
                                        if let Ok(days) =
                                            self.session_search_retention_days.trim().parse::<u64>()
                                        {
                                            action["retention_days"] = json!(days);
                                        }
                                        self.act(action);
                                    }
                                }
                            });
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Retention days").small().weak());
                                ui.add(
                                    egui::TextEdit::singleline(
                                        &mut self.session_search_retention_days,
                                    )
                                    .desired_width(50.0)
                                    .hint_text("none"),
                                );
                            });
                            if let Some(hits) = snapshot
                                .get("session_search_hits")
                                .and_then(Value::as_array)
                            {
                                ui.label(
                                    RichText::new(format!("{} search hits", hits.len()))
                                        .small()
                                        .weak(),
                                );
                                for hit in hits {
                                    ui.label(
                                        RichText::new(format!(
                                            "{} [{}] {}",
                                            text(hit, "source_link"),
                                            text(hit, "kind"),
                                            text(hit, "snippet")
                                        ))
                                        .small(),
                                    );
                                }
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
                        "notifications" => {
                            let data = snapshot.get("notifications").cloned().unwrap_or(Value::Null);
                            let enabled = data.get("enabled").and_then(Value::as_bool).unwrap_or(false);
                            ui.label(
                                RichText::new(format!(
                                    "Notifications | {}",
                                    if enabled { "enabled" } else { "disabled (opt-in)" }
                                ))
                                .small()
                                .weak(),
                            );
                            let quiet = data
                                .get("quiet_hours")
                                .is_some_and(|value| !value.is_null());
                            ui.horizontal(|ui| {
                                if ui
                                    .button(if enabled { "Disable" } else { "Enable" })
                                    .clicked()
                                {
                                    self.act(json!({
                                        "type": "notification_settings",
                                        "enabled": !enabled,
                                    }));
                                }
                                if ui.button("Send test").clicked() {
                                    self.act(json!({
                                        "type": "notification_test",
                                        "event": "test",
                                        "title": "GUI test notification",
                                    }));
                                }
                                if quiet && ui.button("Clear quiet hours").clicked() {
                                    self.act(json!({
                                        "type": "notification_quiet",
                                        "clear": true,
                                    }));
                                }
                            });
                            let channels = data
                                .get("channels")
                                .and_then(Value::as_object)
                                .map_or(0, serde_json::Map::len);
                            let rules = data
                                .get("rules")
                                .and_then(Value::as_array)
                                .cloned()
                                .unwrap_or_default();
                            ui.label(
                                RichText::new(format!(
                                    "{channels} channels | {} rules",
                                    rules.len()
                                ))
                                .small(),
                            );
                            for rule in rules {
                                ui.label(
                                    RichText::new(format!(
                                        "{} | {} | {}",
                                        text(&rule, "id"),
                                        text(&rule, "channel"),
                                        text(&rule, "redaction"),
                                    ))
                                    .monospace(),
                                );
                            }
                            if let Some(audit) = data.get("audit").and_then(Value::as_array) {
                                ui.separator();
                                ui.label(RichText::new("DELIVERY AUDIT").small().weak());
                                for entry in audit.iter().rev().take(6) {
                                    ui.label(
                                        RichText::new(format!(
                                            "{} {} | {}",
                                            text(entry, "rule"),
                                            text(entry, "outcome"),
                                            text(entry, "reason"),
                                        ))
                                        .small(),
                                    );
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
                            Self::render_context_extras(ui, &snapshot);
                        }
                    }
                });
        }

        egui::Panel::bottom("composer").show(ui, |ui| {
            if observer {
                ui.label(
                    RichText::new("Observer view · read-only transcript · input disabled")
                        .color(tokens::colour(&theme, "warning"))
                        .strong(),
                );
                return;
            }
            let queue = snapshot
                .get("queue")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let queue_paused = snapshot
                .get("queue_paused")
                .and_then(Value::as_str)
                .map(str::to_owned);
            let busy = status == "streaming" || status == "permission" || paused;
            if !queue.is_empty()
                || paused
                || queue_paused.is_some()
                || status == "streaming"
                || status == "permission"
            {
                ui.horizontal_wrapped(|ui| {
                    let state = if let Some(reason) = &queue_paused {
                        reason.as_str()
                    } else if paused {
                        "harness paused"
                    } else {
                        "running"
                    };
                    ui.label(
                        RichText::new(format!("Queue {} | {state}", queue.len()))
                            .small()
                            .strong(),
                    );
                    if ui
                        .button(if paused {
                            "Resume harness"
                        } else {
                            "Pause harness"
                        })
                        .clicked()
                    {
                        self.act(if paused {
                            json!({"type": "harness_resume"})
                        } else {
                            json!({"type": "harness_pause"})
                        });
                    }
                    if ui
                        .button(if self.queue_next_round {
                            "Next round"
                        } else {
                            "Next turn"
                        })
                        .on_hover_text("Queued prompt delivery mode")
                        .clicked()
                    {
                        self.queue_next_round = !self.queue_next_round;
                    }
                    if ui
                        .add_enabled(!queue.is_empty(), egui::Button::new("Take next"))
                        .clicked()
                    {
                        self.take_queued();
                    }
                    if ui
                        .add_enabled(!queue.is_empty(), egui::Button::new("Clear queue"))
                        .clicked()
                    {
                        self.act(json!({"type": "queue_clear"}));
                    }
                    if queue_paused.is_some() && ui.button("Resume queue").clicked() {
                        self.act(json!({"type": "queue_resume"}));
                    }
                });
                for item in &queue {
                    let id = text(item, "id").to_owned();
                    let item_text = text(item, "text").to_owned();
                    let mode = if text(item, "mode") == "next_round" {
                        "Next round"
                    } else {
                        "Next turn"
                    };
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(mode).small().weak());
                        ui.label(&item_text);
                        if ui.button("Edit queued").clicked() {
                            self.draft = item_text.clone();
                            self.act(json!({"type": "queue_cancel", "id": id}));
                        }
                        if ui.button("Cancel queued").clicked() {
                            self.act(json!({"type": "queue_cancel", "id": id}));
                        }
                    });
                }
                ui.separator();
            }
            let slash_entries = if self.slash_dismissed {
                Vec::new()
            } else {
                automata_ui::slash::menu_query(&self.draft)
                    .map(|query| {
                        automata_ui::slash::menu_entries(
                            &snapshot,
                            automata_ui::slash::SlashSurface::Gui,
                            query,
                        )
                    })
                    .unwrap_or_default()
            };
            let mut slash_chosen = None;
            if !slash_entries.is_empty() {
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    ui.label(RichText::new("Commands").small().strong());
                    let selected = self.slash_index.min(slash_entries.len() - 1);
                    for (index, entry) in slash_entries.iter().enumerate() {
                        let mut label = format!("{}  {}", entry.name, entry.description);
                        if let Some(arguments) = &entry.arguments {
                            label.push(' ');
                            label.push_str(arguments);
                        }
                        if ui.selectable_label(index == selected, label).clicked() {
                            slash_chosen = Some(index);
                        }
                    }
                });
            }
            if let Some(index) = slash_chosen {
                let entry = slash_entries[index].clone();
                if entry.arguments.is_some() {
                    self.draft = format!("{} ", entry.name);
                    self.slash_dismissed = true;
                    self.slash_index = 0;
                } else {
                    let _ = self.run_gui_slash_entry(Some(ui.ctx()), &snapshot, &entry, "");
                    self.draft.clear();
                    self.slash_index = 0;
                }
            }
            ui.horizontal(|ui| {
                let response = ui.add(
                    egui::TextEdit::multiline(&mut self.draft)
                        .hint_text("Message the agent...")
                        .desired_rows(2)
                        .desired_width(f32::INFINITY),
                );
                let mut slash_consumed_enter = false;
                if response.has_focus() && !slash_entries.is_empty() {
                    let (up, down, tab, esc, enter_key) = ui.input(|input| {
                        (
                            input.key_pressed(egui::Key::ArrowUp),
                            input.key_pressed(egui::Key::ArrowDown),
                            input.key_pressed(egui::Key::Tab),
                            input.key_pressed(egui::Key::Escape),
                            input.key_pressed(egui::Key::Enter) && !input.modifiers.shift,
                        )
                    });
                    let last = slash_entries.len() - 1;
                    if esc {
                        self.slash_dismissed = true;
                    } else if up {
                        self.slash_index = self.slash_index.saturating_sub(1).min(last);
                    } else if down {
                        self.slash_index = (self.slash_index + 1).min(last);
                    } else if tab {
                        let entry = slash_entries[self.slash_index.min(last)].clone();
                        self.draft = format!("{} ", entry.name);
                        self.slash_dismissed = true;
                        self.slash_index = 0;
                    } else if enter_key {
                        let entry = slash_entries[self.slash_index.min(last)].clone();
                        if entry.arguments.is_some() {
                            self.draft = format!("{} ", entry.name);
                            self.slash_dismissed = true;
                        } else {
                            let _ = self.run_gui_slash_entry(Some(ui.ctx()), &snapshot, &entry, "");
                            self.draft.clear();
                        }
                        self.slash_index = 0;
                        slash_consumed_enter = true;
                    }
                }
                let enter = !slash_consumed_enter
                    && response.has_focus()
                    && ui.input(|input| {
                        input.key_pressed(egui::Key::Enter) && !input.modifiers.shift
                    });
                let send_label = if busy { "Queue" } else { "Send" };
                if ui
                    .add_enabled(!self.draft.trim().is_empty(), egui::Button::new(send_label))
                    .clicked()
                    || enter
                {
                    self.submit_draft(Some(ui.ctx()));
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.label("Attachment path");
                ui.add(
                    egui::TextEdit::singleline(&mut self.attach_path)
                        .id(egui::Id::unique("gui-attach-path"))
                        .hint_text("/path/to/file")
                        .desired_width(180.0),
                );
                if ui.button("Attach").clicked() {
                    self.upload_attachment_path();
                }
                if ui.button("Attachments").clicked() {
                    self.load_attachments();
                }
            });
            let draft_ids = gui_draft_attachment_ids(&self.draft);
            if !draft_ids.is_empty() {
                let mut preview_id: Option<String> = None;
                let mut remove_id: Option<String> = None;
                ui.horizontal_wrapped(|ui| {
                    for id in &draft_ids {
                        let name = self
                            .attachments
                            .iter()
                            .find(|item| text(item, "id") == id)
                            .map(|item| text(item, "name").to_owned())
                            .unwrap_or_else(|| id.clone());
                        ui.label(format!("@{name}"));
                        if ui.button(format!("Preview {name}")).clicked() {
                            preview_id = Some(id.clone());
                        }
                        if ui.button(format!("Remove {name}")).clicked() {
                            remove_id = Some(id.clone());
                        }
                    }
                });
                if let Some(id) = preview_id {
                    self.preview_attachment(&id);
                }
                if let Some(id) = remove_id {
                    self.draft = gui_remove_attachment_mention(&self.draft, &id);
                }
            }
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
            if style_name == "pulse" {
                self.render_pulse_statusline(ui, &snapshot, &theme);
            }
        });

        egui::CentralPanel::default().show(ui, |ui| {
            let active_view = match self.workspace_view.as_str() {
                "terminals" | "context" | "instructions" | "symbols" | "subagents" | "debug" => {
                    self.workspace_view.clone()
                }
                _ => String::from("conversation"),
            };
            self.render_workspace_tabs(ui, &snapshot, &theme);
            ui.separator();
            let display_error = self.error.clone().or_else(|| {
                snapshot
                    .get("error")
                    .and_then(Value::as_str)
                    .filter(|value| !value.is_empty())
                    .map(str::to_owned)
            });
            if let Some(error) = display_error {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Connection / error").small().weak());
                    ui.colored_label(tokens::colour(&theme, "danger"), &error);
                    if self.retry_action.is_some() {
                        if ui.button("Retry").clicked()
                            && let Some(action) = self.retry_action.take()
                        {
                            self.act(action);
                        }
                    } else if ui.button("Reconnect").clicked() {
                        self.refresh();
                    }
                });
            }
            if let Some(notice) = self.notice.clone() {
                ui.label(RichText::new(notice).strong());
            }
            if active_view == "conversation"
                && style_name == "pulse"
                && snapshot
                    .get("transcript")
                    .and_then(Value::as_array)
                    .is_none_or(Vec::is_empty)
                && let Some(session_id) = Self::render_pulse_welcome(ui, &snapshot, &theme)
            {
                self.act(serde_json::json!({"type": "select_session", "session": session_id}));
            }
            if active_view != "conversation" {
                match active_view.as_str() {
                    "terminals" => {
                        egui::ScrollArea::vertical().show(ui, |ui| {
                            self.render_terminals_workspace(ui, &snapshot, &theme, observer);
                        });
                    }
                    "context" => {
                        Self::render_context_workspace(ui, &snapshot, &theme);
                    }
                    "instructions" => {
                        Self::render_instructions_workspace(ui, &snapshot, &theme);
                    }
                    "symbols" => {
                        Self::render_symbols_workspace(ui, &snapshot, &theme);
                    }
                    "subagents" => {
                        self.render_subagents_workspace(ui, &snapshot, &theme);
                    }
                    "debug" => {
                        Self::render_debug_workspace(ui, &snapshot);
                    }
                    _ => {}
                }
                return;
            }
            egui::CollapsingHeader::new(RichText::new("Workspace panels").small().weak())
                .default_open(false)
                .show(ui, |ui| {
                    self.render_document_region(ui, &snapshot);
                });
            let hidden = snapshot
                .get("hidden_transcript")
                .and_then(Value::as_array)
                .map_or(0, Vec::len);
            let cell_states = gui_snapshot_cell_states(&snapshot);
            let all_cells_open = cell_states
                .iter()
                .all(|(key, default_open)| self.cell_is_expanded(key, *default_open));
            let cell_toggle_label = if all_cells_open {
                "Collapse all cells"
            } else {
                "Expand all cells"
            };
            let mut clear_search = false;
            let mut undo_rewind = false;
            let mut toggle_cells = false;
            ui.horizontal_wrapped(|ui| {
                ui.label("Search transcript");
                ui.add(
                    egui::TextEdit::singleline(&mut self.search_query)
                        .id(egui::Id::unique("gui-search"))
                        .hint_text("Search transcript...")
                        .desired_width(240.0),
                );
                if ui.button("Clear search").clicked() {
                    clear_search = true;
                }
                if !self.search_query.trim().is_empty() {
                    let query = self.search_query.trim().to_lowercase();
                    let count =
                        snapshot
                            .get("transcript")
                            .and_then(Value::as_array)
                            .map_or(0, |blocks| {
                                blocks
                                    .iter()
                                    .filter(|block| gui_block_matches(block, &query))
                                    .count()
                            });
                    ui.label(format!("{count} matches"));
                }
                if hidden > 0 {
                    ui.label(format!("{hidden} hidden by rewind"));
                    if ui.button("Undo rewind").clicked() {
                        undo_rewind = true;
                    }
                }
                if !cell_states.is_empty() && ui.button(cell_toggle_label).clicked() {
                    toggle_cells = true;
                }
            });
            if clear_search {
                self.search_query.clear();
            }
            if undo_rewind {
                self.act(json!({"type": "rewind_undo"}));
            }
            if toggle_cells {
                self.toggle_all_cells(&snapshot);
            }
            let query = self.search_query.trim().to_lowercase();
            let has_terminals = snapshot
                .get("terminals")
                .and_then(Value::as_array)
                .is_some_and(|items| !items.is_empty());
            egui::ScrollArea::vertical()
                .stick_to_bottom(true)
                .show(ui, |ui| {
                    if has_terminals {
                        let terminals = gui_ordered_terminals(&snapshot);
                        let running = terminals
                            .iter()
                            .filter(|terminal| {
                                terminal.get("state").and_then(Value::as_str) == Some("running")
                            })
                            .count();
                        let unread: u64 = terminals
                            .iter()
                            .filter_map(|terminal| terminal.get("unread").and_then(Value::as_u64))
                            .sum();
                        let observer_note = if gui_observer_active(&snapshot) {
                            " | observer read-only"
                        } else {
                            ""
                        };
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                RichText::new(format!(
                                    "{} terminal(s) | {} running | {} unread{}",
                                    terminals.len(),
                                    running,
                                    unread,
                                    observer_note
                                ))
                                .monospace()
                                .strong()
                                .color(tokens::colour(&theme, "accent")),
                            );
                            if ui.button("Open Terminals").clicked() {
                                self.workspace_view = String::from("terminals");
                            }
                        });
                        let ids = terminals
                            .iter()
                            .map(|terminal| {
                                let id =
                                    terminal.get("id").and_then(Value::as_str).unwrap_or("main");
                                let state = terminal
                                    .get("state")
                                    .and_then(Value::as_str)
                                    .unwrap_or("idle");
                                format!("{id} {state}")
                            })
                            .collect::<Vec<_>>()
                            .join(" | ");
                        ui.label(RichText::new(ids).small().weak());
                        ui.add_space(8.0);
                    }
                    if let Some(blocks) = snapshot.get("transcript").and_then(Value::as_array) {
                        let mut shown = 0usize;
                        for (index, block) in blocks.iter().enumerate() {
                            if has_terminals && text(block, "type") == "cell" {
                                continue;
                            }
                            if !gui_block_matches(block, &query) {
                                continue;
                            }
                            shown += 1;
                            ui.push_id(index, |ui| {
                                self.render_block(ui, block, index, observer, &theme);
                            });
                            ui.add_space(10.0);
                        }
                        if shown == 0 && !query.is_empty() {
                            ui.label("No transcript matches.");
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
                        (
                            "style:atrium",
                            "Style: Atrium",
                            "Daylight studio with pill tabs and open margins",
                        ),
                        (
                            "style:foundry",
                            "Style: Foundry",
                            "Warm graphite workshop with numbered tabs and square edges",
                        ),
                        (
                            "style:nocturne",
                            "Style: Nocturne",
                            "Plum dusk reading room with centered quiet tabs",
                        ),
                        ("search", "Search transcript", "Filter transcript messages"),
                        (
                            "goal",
                            "Goal panel",
                            "Set, pause, complete or clear the goal",
                        ),
                        ("graph", "Graph inspector", "Inspect workspace graph facts"),
                        (
                            "attachments",
                            "Manage attachments",
                            "List session attachments",
                        ),
                        (
                            "pause-harness",
                            "Pause or resume harness",
                            "Control prompt delivery",
                        ),
                        (
                            "undo-rewind",
                            "Undo last rewind",
                            "Restore hidden transcript suffix",
                        ),
                        (
                            "clear-queue",
                            "Clear queued prompts",
                            "Drop waiting follow-up prompts",
                        ),
                        ("reconnect", "Reconnect", "Reload state from the backend"),
                        ("help", "Keyboard shortcuts", "Open help"),
                    ];
                    let query = self.palette_query.to_lowercase();
                    for (id, label, description) in commands {
                        if observer
                            && matches!(
                                id,
                                "new-session" | "pause-harness" | "clear-queue" | "undo-rewind"
                            )
                        {
                            continue;
                        }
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
                                other if other.starts_with("style:") => {
                                    let style = other.strip_prefix("style:").unwrap_or("loom");
                                    save_style_preference(style);
                                    self.act(
                                        serde_json::json!({"type": "set_style", "style": style}),
                                    );
                                }
                                "search" => {
                                    ui.ctx().memory_mut(|memory| {
                                        memory.request_focus(egui::Id::unique("gui-search"))
                                    });
                                }
                                "goal" => {
                                    self.inspector_tab = String::from("goal");
                                    self.inspector_open = true;
                                }
                                "graph" => {
                                    self.inspector_tab = String::from("graph");
                                    self.inspector_open = true;
                                }
                                "attachments" => self.load_attachments(),
                                "pause-harness" => {
                                    let paused = snapshot
                                        .get("paused")
                                        .and_then(Value::as_bool)
                                        .unwrap_or(false);
                                    self.act(if paused {
                                        json!({"type": "harness_resume"})
                                    } else {
                                        json!({"type": "harness_pause"})
                                    });
                                }
                                "undo-rewind" => self.act(json!({"type": "rewind_undo"})),
                                "clear-queue" => self.act(json!({"type": "queue_clear"})),
                                "reconnect" => self.refresh(),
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
                    ui.label("Ctrl F - Search transcript");
                    ui.label("Enter - Send prompt");
                    ui.label("Shift+Enter - New line");
                    ui.label("Esc - Close overlay");
                    ui.label("F1 - Open help");
                    ui.label("Alt-1..7 - Switch view tabs");
                    ui.label("Cell headers - Fold or reveal REPL cell output");
                    ui.label(
                        "Terminal tabs - Select a terminal pane; Replay & journal Review/Fork",
                    );
                    ui.label("Theme - Cycle bundled theme; Reduce motion - disable animation");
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
        if let Some(dialog) = self.rewind_dialog.clone() {
            let mut open = true;
            let mut action: Option<Value> = None;
            let mut cancel = false;
            egui::Window::new("Rewind conversation")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .open(&mut open)
                .show(ctx, |ui| {
                    ui.label(&dialog.preview);
                    ui.label(
                        RichText::new("Later messages are hidden from this conversation; the audit log keeps them.")
                            .small()
                            .weak(),
                    );
                    ui.checkbox(
                        &mut self.rewind_restore_workspace,
                        "Also restore workspace Git checkpoint",
                    );
                    ui.horizontal(|ui| {
                        if ui.button("Confirm rewind").clicked() {
                            action = Some(json!({
                                "type": "rewind",
                                "index": dialog.index,
                                "expected_revision": dialog.expected_revision,
                                "restore_workspace": self.rewind_restore_workspace,
                            }));
                        }
                        if ui.button("Fork from here").clicked() {
                            action = Some(json!({
                                "type": "rewind_fork",
                                "index": dialog.index,
                                "expected_revision": dialog.expected_revision,
                            }));
                        }
                        if ui.button("Cancel rewind").clicked() {
                            cancel = true;
                        }
                    });
                });
            if let Some(action) = action {
                self.act(action);
                self.rewind_dialog = None;
            } else if !open || cancel {
                self.rewind_dialog = None;
            }
        }
        if self.attachments_open {
            let attachments = self.attachments.clone();
            let mut open = true;
            let mut preview: Option<String> = None;
            let mut close_clicked = false;
            egui::Window::new("Session attachments")
                .collapsible(false)
                .resizable(true)
                .default_size([460.0, 320.0])
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .open(&mut open)
                .show(ctx, |ui| {
                    if attachments.is_empty() {
                        ui.label("No stored attachments for this session.");
                    }
                    for item in &attachments {
                        let id = text(item, "id");
                        let name = text(item, "name");
                        let kind = text(item, "kind");
                        let bytes = item.get("bytes").and_then(Value::as_u64).unwrap_or(0);
                        ui.horizontal(|ui| {
                            ui.label(format!("{name} | {kind} | {bytes} bytes"));
                            if ui.button(format!("Preview {name}")).clicked() {
                                preview = Some(id.to_owned());
                            }
                        });
                    }
                    if ui.button("Close attachments").clicked() {
                        close_clicked = true;
                    }
                });
            if close_clicked {
                open = false;
            }
            if let Some(id) = preview {
                self.preview_attachment(&id);
            }
            if !open {
                self.attachments_open = false;
            }
        }
        if let Some(preview) = self.attachment_preview.clone() {
            let mut open = true;
            egui::Window::new("Attachment preview")
                .collapsible(false)
                .resizable(true)
                .default_size([560.0, 360.0])
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .open(&mut open)
                .show(ctx, |ui| {
                    ui.monospace(&preview);
                });
            if !open {
                self.attachment_preview = None;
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
                            if !self.document_read_only
                                && ui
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
                            if self.document_read_only {
                                ui.label(
                                    RichText::new(format!("{label}: {value}")).color(palette.muted),
                                );
                            } else if *kind == Intrinsic::Input {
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
                            if self.document_read_only {
                                ui.label(
                                    RichText::new(format!(
                                        "{}: {}",
                                        text.as_deref().unwrap_or(label),
                                        if checked { "on" } else { "off" }
                                    ))
                                    .color(palette.muted),
                                );
                            } else if ui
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
        if self.document_read_only {
            return;
        }
        match action {
            ActionId::NewSession => self.act(json!({"type": "new_session"})),
            ActionId::Cancel => self.act(json!({"type": "cancel"})),
            ActionId::Submit => {
                self.submit_draft(None);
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
    fn render_goal_panel_gui(&mut self, ui: &mut egui::Ui, snapshot: &Value) {
        let goal = snapshot.get("goal").cloned().unwrap_or(Value::Null);
        if goal.is_object() {
            ui.label(RichText::new("GOAL").small().weak());
            ui.label(RichText::new(text(&goal, "objective")).strong());
            ui.label(
                RichText::new(format!("status {}", text(&goal, "status")))
                    .small()
                    .strong(),
            );
            ui.label(format!(
                "tokens {} / {} | turns {} / {}",
                goal.get("tokens_used").and_then(Value::as_u64).unwrap_or(0),
                goal.get("token_budget")
                    .and_then(Value::as_u64)
                    .unwrap_or(0),
                goal.get("turns_used").and_then(Value::as_u64).unwrap_or(0),
                goal.get("turn_budget").and_then(Value::as_u64).unwrap_or(0),
            ));
            let evidence = text(&goal, "evidence");
            if !evidence.is_empty() {
                ui.label(format!("evidence: {evidence}"));
            }
        } else {
            ui.label("No goal set for this session.");
        }
        ui.separator();
        ui.label("Objective");
        ui.add(
            egui::TextEdit::singleline(&mut self.goal_objective)
                .id(egui::Id::unique("gui-goal-objective"))
                .hint_text("What should the agent finish?"),
        );
        let mut action: Option<Value> = None;
        ui.horizontal_wrapped(|ui| {
            if ui.button("Set goal").clicked() {
                let objective = self.goal_objective.trim().to_owned();
                if objective.is_empty() {
                    self.error = Some(String::from("a goal objective is required"));
                } else {
                    action = Some(json!({
                        "type": "goal_action", "action": "set", "objective": objective
                    }));
                    self.goal_objective.clear();
                }
            }
            if ui.button("Pause goal").clicked() {
                action = Some(json!({"type": "goal_action", "action": "pause"}));
            }
            if ui.button("Resume goal").clicked() {
                action = Some(json!({"type": "goal_action", "action": "resume"}));
            }
            if ui.button("Clear goal").clicked() {
                action = Some(json!({"type": "goal_action", "action": "clear"}));
            }
        });
        ui.separator();
        ui.label("Completion evidence");
        ui.add(
            egui::TextEdit::singleline(&mut self.goal_evidence)
                .id(egui::Id::unique("gui-goal-evidence"))
                .hint_text("Proof that the objective is done"),
        );
        if ui.button("Complete goal").clicked() {
            let evidence = self.goal_evidence.trim().to_owned();
            if evidence.is_empty() {
                self.error = Some(String::from("evidence is required to complete a goal"));
            } else {
                action = Some(json!({
                    "type": "goal_action", "action": "complete", "evidence": evidence
                }));
                self.goal_evidence.clear();
            }
        }
        if let Some(action) = action {
            self.act(action);
        }
    }

    fn render_graph_panel_gui(&mut self, ui: &mut egui::Ui, snapshot: &Value) {
        let graph = snapshot.get("graph").cloned().unwrap_or(Value::Null);
        let nodes = graph
            .get("nodes")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let edges = graph
            .get("edges")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        ui.label(RichText::new("GRAPH INSPECTOR").small().weak());
        ui.add(
            egui::TextEdit::singleline(&mut self.graph_filter)
                .id(egui::Id::unique("gui-graph-filter"))
                .hint_text("Filter nodes and edges..."),
        );
        let filter = self.graph_filter.trim().to_lowercase();
        let matches = |value: &Value, fields: &[&str]| -> bool {
            filter.is_empty()
                || fields.iter().any(|field| {
                    value
                        .get(*field)
                        .and_then(Value::as_str)
                        .is_some_and(|field_value| field_value.to_lowercase().contains(&filter))
                })
        };
        let visible_nodes: Vec<&Value> = nodes
            .iter()
            .filter(|node| matches(node, &["id", "kind", "label", "path", "detail"]))
            .collect();
        let visible_edges: Vec<&Value> = edges
            .iter()
            .filter(|edge| matches(edge, &["from", "to", "kind"]))
            .collect();
        ui.label(format!(
            "{} / {} nodes | {} / {} edges",
            visible_nodes.len(),
            nodes.len(),
            visible_edges.len(),
            edges.len()
        ));
        if nodes.is_empty() {
            ui.label("No graph index data is available for this session.");
            return;
        }
        if visible_nodes.is_empty() {
            ui.label("No graph nodes match this filter.");
        }
        for node in visible_nodes {
            let id = text(node, "id");
            ui.label(format!(
                "{} | {} | {}:{} | {}",
                text(node, "label"),
                text(node, "kind"),
                text(node, "path"),
                node.get("line").and_then(Value::as_u64).unwrap_or(0),
                if text(node, "detail").is_empty() {
                    id
                } else {
                    text(node, "detail")
                }
            ));
        }
        for edge in visible_edges {
            ui.label(format!(
                "{} -> {} | {}",
                text(edge, "from"),
                text(edge, "to"),
                text(edge, "kind")
            ));
        }
    }

    fn render_context_extras(ui: &mut egui::Ui, snapshot: &Value) {
        ui.separator();
        ui.label(RichText::new("INSTRUCTIONS").small().weak());
        if let Some(items) = snapshot.get("instructions").and_then(Value::as_array) {
            if items.is_empty() {
                ui.label(
                    RichText::new("No instruction fragments recorded.")
                        .small()
                        .weak(),
                );
            }
            for item in items {
                ui.label(format!(
                    "{} | {} | {} | {} tokens",
                    text(item, "name"),
                    text(item, "kind"),
                    text(item, "source"),
                    item.get("tokens").and_then(Value::as_u64).unwrap_or(0)
                ));
            }
        }
        ui.separator();
        ui.label(RichText::new("SYMBOLS").small().weak());
        if let Some(items) = snapshot.get("symbols").and_then(Value::as_array) {
            if items.is_empty() {
                ui.label(RichText::new("No annotated symbols yet.").small().weak());
            }
            for item in items {
                ui.label(format!(
                    "{} | {} | {}:{}",
                    text(item, "name"),
                    text(item, "kind"),
                    text(item, "source"),
                    item.get("line").and_then(Value::as_u64).unwrap_or(0)
                ));
            }
        }
        ui.separator();
        ui.label(RichText::new("SUBAGENTS").small().weak());
        if let Some(items) = snapshot.get("subagents").and_then(Value::as_array) {
            if items.is_empty() {
                ui.label(
                    RichText::new("No subagent runs in this session.")
                        .small()
                        .weak(),
                );
            }
            for item in items {
                ui.label(format!(
                    "{} | {} | {} | {} tokens",
                    text(item, "task"),
                    text(item, "status"),
                    text(item, "role"),
                    item.get("tokens").and_then(Value::as_u64).unwrap_or(0)
                ));
                if let Some(trace) = item.get("trace").and_then(Value::as_array) {
                    let lines: Vec<&str> = trace.iter().filter_map(Value::as_str).collect();
                    if !lines.is_empty() {
                        ui.collapsing("Trace", |ui| {
                            for line in lines {
                                ui.label(RichText::new(line).monospace().small());
                            }
                        });
                    }
                }
            }
        }
    }
}

impl AutomataGui {
    fn render_workspace_tabs(
        &mut self,
        ui: &mut egui::Ui,
        snapshot: &Value,
        theme: &automata_ui::Theme,
    ) {
        const VIEWS: [(&str, &str); 7] = [
            ("conversation", "Conversation"),
            ("terminals", "Terminals"),
            ("context", "Context"),
            ("instructions", "Instructions"),
            ("symbols", "Symbols"),
            ("subagents", "Subagents"),
            ("debug", "Debug raw"),
        ];
        let terminal_count = if snapshot
            .get("terminals")
            .and_then(Value::as_array)
            .is_some_and(|items| !items.is_empty())
        {
            snapshot
                .get("terminals")
                .and_then(Value::as_array)
                .map_or(0, Vec::len)
        } else {
            snapshot
                .get("repl")
                .and_then(|repl| repl.get("count"))
                .and_then(Value::as_u64)
                .unwrap_or(0) as usize
        };
        let context_percent = snapshot
            .get("context")
            .and_then(|context| context.get("percent"))
            .and_then(Value::as_u64);
        let counts: [Option<String>; 7] = [
            None,
            (terminal_count > 0).then(|| terminal_count.to_string()),
            context_percent.map(|percent| format!("{percent}%")),
            snapshot
                .get("instructions")
                .and_then(Value::as_array)
                .filter(|items| !items.is_empty())
                .map(|items| items.len().to_string()),
            snapshot
                .get("symbols")
                .and_then(Value::as_array)
                .filter(|items| !items.is_empty())
                .map(|items| items.len().to_string()),
            snapshot
                .get("subagents")
                .and_then(Value::as_array)
                .filter(|items| !items.is_empty())
                .map(|items| items.len().to_string()),
            None,
        ];
        let current = self.workspace_view.clone();
        let mut chosen: Option<String> = None;
        ui.horizontal_wrapped(|ui| {
            for ((id, label), count) in VIEWS.iter().zip(counts.iter()) {
                let mut text = (*label).to_owned();
                if let Some(count) = count {
                    text.push_str(&format!("  {count}"));
                }
                let selected = current == *id;
                let colour = if selected {
                    tokens::colour(theme, "accent")
                } else {
                    tokens::colour(theme, "muted")
                };
                if ui
                    .selectable_label(
                        selected,
                        RichText::new(text).strong().size(13.0).color(colour),
                    )
                    .clicked()
                {
                    chosen = Some((*id).to_owned());
                }
            }
        });
        if let Some(view) = chosen {
            self.workspace_view = view;
        }
    }

    fn render_workspace_heading(
        ui: &mut egui::Ui,
        theme: &automata_ui::Theme,
        title: &str,
        subtitle: &str,
    ) {
        ui.label(
            RichText::new(title)
                .size(20.0)
                .strong()
                .color(tokens::colour(theme, "text")),
        );
        ui.label(RichText::new(subtitle).small().weak());
        ui.add_space(6.0);
    }

    fn render_terminals_workspace(
        &mut self,
        ui: &mut egui::Ui,
        snapshot: &Value,
        theme: &automata_ui::Theme,
        observer: bool,
    ) {
        ui.horizontal(|ui| {
            Self::render_workspace_heading(
                ui,
                theme,
                "Terminals",
                "Each terminal the agent created has its own tab. Select one to inspect its runs, tools and transcript.",
            );
            if observer {
                ui.label(
                    RichText::new("read-only observer")
                        .small()
                        .strong()
                        .color(tokens::colour(theme, "focus")),
                );
            }
        });
        let cell_states = gui_snapshot_cell_states(snapshot);
        if !cell_states.is_empty() {
            let all_open = cell_states
                .iter()
                .all(|(key, default_open)| self.cell_is_expanded(key, *default_open));
            let label = if all_open {
                "Collapse all cells"
            } else {
                "Expand all cells"
            };
            if ui.button(label).clicked() {
                self.toggle_all_cells(snapshot);
            }
        }
        let terminals = gui_ordered_terminals(snapshot);
        if terminals.is_empty() {
            ui.label("No terminals recorded for this session.");
            return;
        }
        let selected_id = self
            .terminal_selected
            .as_deref()
            .filter(|wanted| {
                terminals
                    .iter()
                    .any(|terminal| terminal.get("id").and_then(Value::as_str) == Some(*wanted))
            })
            .map(str::to_owned)
            .unwrap_or_else(|| {
                terminals[0]
                    .get("id")
                    .and_then(Value::as_str)
                    .unwrap_or("main")
                    .to_owned()
            });
        self.terminal_selected = Some(selected_id.clone());
        let mut chosen: Option<String> = None;
        ui.horizontal_wrapped(|ui| {
            for terminal in &terminals {
                let id = terminal.get("id").and_then(Value::as_str).unwrap_or("main");
                let state = terminal
                    .get("state")
                    .and_then(Value::as_str)
                    .unwrap_or("idle");
                let unread = terminal.get("unread").and_then(Value::as_u64).unwrap_or(0);
                let mut label = format!("{id} | {state}");
                if unread > 0 {
                    label.push_str(&format!(" | {unread} unread"));
                }
                let selected = id == selected_id;
                if ui
                    .selectable_label(selected, RichText::new(label).monospace())
                    .clicked()
                {
                    chosen = Some(id.to_owned());
                }
            }
        });
        if let Some(id) = chosen {
            self.terminal_selected = Some(id);
        }
        let selected_id = self.terminal_selected.clone().unwrap_or(selected_id);
        let Some(terminal) = terminals.iter().find(|terminal| {
            terminal.get("id").and_then(Value::as_str) == Some(selected_id.as_str())
        }) else {
            return;
        };
        let state = terminal
            .get("state")
            .and_then(Value::as_str)
            .unwrap_or("idle");
        let state_colour = match state {
            "running" => tokens::colour(theme, "warning"),
            "exited" => tokens::colour(theme, "success"),
            "interrupted" | "terminated" => tokens::colour(theme, "danger"),
            _ => tokens::colour(theme, "muted"),
        };
        let purpose = terminal
            .get("purpose")
            .and_then(Value::as_str)
            .unwrap_or("python terminal");
        let unread = terminal.get("unread").and_then(Value::as_u64).unwrap_or(0);
        let border = tokens::colour(theme, "border");
        let surface = tokens::colour(theme, "surface");
        let accent = tokens::colour(theme, "accent");
        egui::Frame::group(ui.style())
            .fill(surface)
            .stroke(egui::Stroke::new(1.0, border))
            .inner_margin(12.0)
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(format!("[{selected_id}]"))
                            .monospace()
                            .strong()
                            .color(accent),
                    );
                    ui.label(RichText::new(purpose).strong());
                    ui.label(
                        RichText::new(format!("[{state}]"))
                            .monospace()
                            .small()
                            .color(state_colour),
                    );
                    if unread > 0 {
                        ui.label(
                            RichText::new(format!("{unread} unread"))
                                .small()
                                .color(tokens::colour(theme, "warning")),
                        );
                    }
                });
                ui.label(
                    RichText::new(gui_terminal_tools_line(terminal).trim())
                        .monospace()
                        .small()
                        .weak(),
                );
                if observer {
                    ui.label(
                        RichText::new("OBSERVER | READ-ONLY | no input/run/terminate")
                            .small()
                            .strong()
                            .color(tokens::colour(theme, "warning")),
                    );
                }
                let runs: std::collections::BTreeMap<String, GuiReplayRun> =
                    gui_replay_runs(snapshot)
                        .into_iter()
                        .filter(|run| run.terminal_id == selected_id)
                        .map(|run| (run.run_id.clone(), run))
                        .collect();
                let mut lines = terminal_transcript_lines(snapshot, Some(&selected_id));
                if lines
                    .first()
                    .is_some_and(|line| line.starts_with("OBSERVER"))
                {
                    lines.remove(0);
                }
                let header_marker = format!("[{selected_id}]");
                if lines
                    .first()
                    .is_some_and(|line| line.starts_with(&header_marker))
                {
                    lines.remove(0);
                }
                if lines
                    .first()
                    .is_some_and(|line| line.trim_start().starts_with("REPL-Tools:"))
                {
                    lines.remove(0);
                }
                let mut preamble: Vec<String> = Vec::new();
                let mut segments: Vec<(String, Vec<String>)> = Vec::new();
                let mut current: Option<(String, Vec<String>)> = None;
                for line in lines {
                    if let Some(rest) = line.trim_start().strip_prefix("── run ") {
                        if let Some((run_id, run_lines)) = current.take() {
                            segments.push((run_id, run_lines));
                        }
                        let run_id = rest.trim_end_matches(" ──").trim().to_owned();
                        current = Some((run_id, Vec::new()));
                    } else if let Some((_, run_lines)) = current.as_mut() {
                        run_lines.push(line);
                    } else {
                        preamble.push(line);
                    }
                }
                if let Some((run_id, run_lines)) = current.take() {
                    segments.push((run_id, run_lines));
                }
                ui.add_space(4.0);
                egui::ScrollArea::vertical()
                    .id_salt(("gui-terminal-pane", selected_id.clone()))
                    .max_height(360.0)
                    .show(ui, |ui| {
                        for line in &preamble {
                            if !line.trim().is_empty() {
                                ui.monospace(line);
                            }
                        }
                        for (run_id, run_lines) in &segments {
                            let run = runs.get(run_id);
                            let state = run.map_or("running", |run| run.state.as_str());
                            let default_open = state == "error";
                            let key = gui_run_key(&selected_id, run_id);
                            let expanded = self.cell_is_expanded(&key, default_open);
                            let summary =
                                run.map_or_else(String::new, |run| gui_run_summary(&run.events));
                            let marker = if expanded { "v" } else { ">" };
                            let header = if summary.is_empty() {
                                format!("{marker} run {run_id} | {state}")
                            } else {
                                format!("{marker} run {run_id} | {state} | {summary}")
                            };
                            ui.horizontal(|ui| {
                                if ui
                                    .button(RichText::new(header).monospace().small())
                                    .clicked()
                                {
                                    self.toggle_cell(&key, default_open);
                                }
                                if let Some(run) = run {
                                    if let Some(index) = run.cell_index {
                                        ui.label(
                                            RichText::new(format!("cell {index}")).small().weak(),
                                        );
                                        if state == "ok"
                                            && !observer
                                            && ui.button("Rerun").clicked()
                                        {
                                            self.act(serde_json::json!({
                                                "type": "rerun",
                                                "cell": index
                                            }));
                                        }
                                    }
                                }
                            });
                            if expanded {
                                for line in run_lines {
                                    if !line.trim().is_empty() {
                                        ui.monospace(line);
                                    }
                                }
                            } else if state == "running" {
                                let non_empty: Vec<&String> = run_lines
                                    .iter()
                                    .filter(|line| !line.trim().is_empty())
                                    .collect();
                                let start = non_empty.len().saturating_sub(3);
                                for line in &non_empty[start..] {
                                    ui.label(RichText::new(*line).monospace().small().weak());
                                }
                            }
                        }
                    });
            });
        self.render_replay_journal_gui(ui, snapshot, theme, observer, Some(selected_id.as_str()));
    }

    fn render_replay_journal_gui(
        &mut self,
        ui: &mut egui::Ui,
        snapshot: &Value,
        theme: &automata_ui::Theme,
        observer: bool,
        terminal_filter: Option<&str>,
    ) {
        let runs: Vec<GuiReplayRun> = gui_replay_runs(snapshot)
            .into_iter()
            .filter(|run| terminal_filter.is_none_or(|terminal| run.terminal_id == terminal))
            .collect();
        if runs.is_empty() {
            return;
        }
        ui.add_space(10.0);
        ui.label(RichText::new("Replay & journal").strong());
        ui.label(
            RichText::new(if observer {
                "Recorded replay exact | fork disabled | live re-execution can diverge"
            } else {
                "Recorded replay exact | fork branches session | live re-execution can diverge"
            })
            .small()
            .weak(),
        );
        for run in &runs {
            let key = (run.terminal_id.clone(), run.run_id.clone());
            ui.horizontal_wrapped(|ui| {
                ui.monospace(run.head_line().trim());
                let reviewing = self.replay_review.as_ref() == Some(&key);
                let review_label = if reviewing {
                    format!("Hide review {}", run.run_id)
                } else {
                    format!("Review {}", run.run_id)
                };
                if ui.button(review_label).clicked() {
                    if reviewing {
                        self.replay_review = None;
                    } else {
                        self.replay_review = Some(key.clone());
                    }
                }
                if !observer
                    && let Some(index) = run.cell_index
                    && ui
                        .button(format!("Fork from here {}", run.run_id))
                        .clicked()
                {
                    let preview = format!("Fork session before cell {index}");
                    self.request_rewind(index, preview);
                }
            });
            if self.replay_review.as_ref() == Some(&key) {
                let omitted = run.events.len().saturating_sub(MAX_GUI_REPLAY_EVENTS);
                if omitted > 0 {
                    ui.monospace(format!(
                        "{omitted} earlier event(s) omitted (bounded journal)"
                    ));
                }
                for event in &run.events[omitted..] {
                    ui.monospace(GuiReplayRun::event_line(event));
                }
            }
        }
        let _ = theme;
    }

    fn render_context_workspace(ui: &mut egui::Ui, snapshot: &Value, theme: &automata_ui::Theme) {
        Self::render_workspace_heading(
            ui,
            theme,
            "Context",
            "What the model sees now: budget, retained sections, annotations and captured rounds.",
        );
        let Some(context) = snapshot.get("context") else {
            ui.label("No context captured yet.");
            return;
        };
        let percent = context.get("percent").and_then(Value::as_u64).unwrap_or(0);
        let used = context.get("used").and_then(Value::as_u64).unwrap_or(0);
        let window = context.get("window").and_then(Value::as_u64).unwrap_or(0);
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.add(
                egui::ProgressBar::new(f32::from(u8::try_from(percent.min(100)).unwrap_or(100)) / 100.0)
                    .text(format!("{percent}% | {used} of {window} tokens")),
            );
            if let Some(sections) = context.get("sections").and_then(Value::as_array) {
                if !sections.is_empty() {
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new("SECTIONS")
                            .small()
                            .strong()
                            .color(tokens::colour(theme, "accent")),
                    );
                    egui::Grid::new("gui-context-sections")
                        .num_columns(2)
                        .striped(true)
                        .show(ui, |ui| {
                            for section in sections {
                                ui.label(text(section, "label"));
                                ui.monospace(format!(
                                    "{} tok",
                                    section.get("tokens").and_then(Value::as_u64).unwrap_or(0)
                                ));
                                ui.end_row();
                            }
                        });
                }
            }
            egui::Frame::group(ui.style())
                .fill(tokens::colour(theme, "surface"))
                .inner_margin(10.0)
                .show(ui, |ui| {
                    ui.label(
                        RichText::new("ANNOTATIONS KEPT THROUGH COMPACTION")
                            .small()
                            .strong()
                            .color(tokens::colour(theme, "accent")),
                    );
                    let annotations = snapshot
                        .get("repl")
                        .and_then(|repl| repl.get("annotations"))
                        .and_then(Value::as_array)
                        .cloned()
                        .unwrap_or_default();
                    if annotations.is_empty() {
                        ui.label(RichText::new("No annotations retained.").small().weak());
                    }
                    for annotation in annotations {
                        let state = text(&annotation, "state");
                        let colour = match state {
                            "pinned" => tokens::colour(theme, "success"),
                            "stale" => tokens::colour(theme, "warning"),
                            _ => tokens::colour(theme, "muted"),
                        };
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new(text(&annotation, "name")).monospace().strong());
                            ui.label(RichText::new(state).small().color(colour));
                        });
                        ui.label(RichText::new(text(&annotation, "summary")).small());
                    }
                });
            ui.add_space(10.0);
            ui.label(
                RichText::new("CAPTURED ROUNDS")
                    .small()
                    .strong()
                    .color(tokens::colour(theme, "accent")),
            );
            let rounds = context
                .get("rounds")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            if rounds.is_empty() {
                ui.label(RichText::new("No context rounds captured yet.").small().weak());
            }
            for (index, round) in rounds.iter().enumerate() {
                let turn = round.get("turn").and_then(Value::as_u64).unwrap_or(0);
                let number = round.get("round").and_then(Value::as_u64).unwrap_or(0);
                let prompt = round
                    .get("prompt_tokens")
                    .and_then(Value::as_u64)
                    .unwrap_or(0);
                let completion = round
                    .get("completion_tokens")
                    .and_then(Value::as_u64)
                    .unwrap_or(0);
                egui::CollapsingHeader::new(format!(
                    "turn {turn} | round {number} | prompt {prompt} tok | completion {completion} tok"
                ))
                .id_salt(("gui-context-round", index))
                .default_open(index == 0)
                .show(ui, |ui| {
                    if let Some(messages) = round.get("messages").and_then(Value::as_array) {
                        for message in messages {
                            let role = text(message, "role");
                            let tokens = message
                                .get("tokens_est")
                                .and_then(Value::as_u64)
                                .unwrap_or(0);
                            let role_colour = match role {
                                "user" => tokens::colour(theme, "accent"),
                                "assistant" => tokens::colour(theme, "success"),
                                _ => tokens::colour(theme, "muted"),
                            };
                            egui::Frame::group(ui.style())
                                .fill(tokens::colour(theme, "bg"))
                                .inner_margin(8.0)
                                .show(ui, |ui| {
                                    ui.horizontal_wrapped(|ui| {
                                        ui.label(
                                            RichText::new(role.to_uppercase())
                                                .small()
                                                .strong()
                                                .color(role_colour),
                                        );
                                        ui.label(
                                            RichText::new(format!(
                                                "#{} | ~{tokens} tok",
                                                message.get("n").and_then(Value::as_u64).unwrap_or(0)
                                            ))
                                            .small()
                                            .weak(),
                                        );
                                        let meta = text(message, "meta");
                                        if !meta.is_empty() {
                                            ui.label(RichText::new(meta).small().weak());
                                        }
                                    });
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(text(message, "text")).size(12.5),
                                        )
                                        .wrap(),
                                    );
                                });
                        }
                    }
                });
            }
        });
    }

    fn render_instructions_workspace(
        ui: &mut egui::Ui,
        snapshot: &Value,
        theme: &automata_ui::Theme,
    ) {
        Self::render_workspace_heading(
            ui,
            theme,
            "Instructions",
            "Prompt fragments injected into this session, in precedence order.",
        );
        let items = snapshot
            .get("instructions")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        if items.is_empty() {
            ui.label("No instruction fragments recorded for this session.");
            return;
        }
        egui::ScrollArea::vertical().show(ui, |ui| {
            for item in &items {
                egui::Frame::group(ui.style())
                    .fill(tokens::colour(theme, "surface"))
                    .inner_margin(10.0)
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new(text(item, "name")).strong());
                            ui.label(
                                RichText::new(text(item, "kind"))
                                    .small()
                                    .monospace()
                                    .color(tokens::colour(theme, "accent")),
                            );
                            let precedence =
                                item.get("precedence").and_then(Value::as_u64).unwrap_or(0);
                            let tokens = item.get("tokens").and_then(Value::as_u64).unwrap_or(0);
                            ui.label(
                                RichText::new(format!(
                                    "precedence {precedence} | {tokens} tok | {}",
                                    if item.get("active").and_then(Value::as_bool) == Some(false) {
                                        "inactive"
                                    } else {
                                        "active"
                                    }
                                ))
                                .small()
                                .weak(),
                            );
                        });
                        ui.label(
                            RichText::new(format!(
                                "{} | hash {} | {}",
                                text(item, "source"),
                                text(item, "hash"),
                                text(item, "injected")
                            ))
                            .small()
                            .monospace()
                            .weak(),
                        );
                        let preview = item
                            .get("preview")
                            .or_else(|| item.get("text"))
                            .and_then(Value::as_str)
                            .unwrap_or("");
                        ui.add(
                            egui::Label::new(RichText::new(preview).monospace().size(11.5)).wrap(),
                        );
                    });
                ui.add_space(6.0);
            }
        });
    }

    fn render_symbols_workspace(ui: &mut egui::Ui, snapshot: &Value, theme: &automata_ui::Theme) {
        Self::render_workspace_heading(
            ui,
            theme,
            "Symbols",
            "Annotated definitions that persist with the session across compaction.",
        );
        let items = snapshot
            .get("symbols")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        if items.is_empty() {
            ui.label("No annotated symbols yet.");
            return;
        }
        egui::ScrollArea::vertical().show(ui, |ui| {
            for item in &items {
                egui::Frame::group(ui.style())
                    .fill(tokens::colour(theme, "surface"))
                    .inner_margin(10.0)
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                RichText::new(text(item, "name"))
                                    .monospace()
                                    .strong()
                                    .color(tokens::colour(theme, "accent")),
                            );
                            ui.label(RichText::new(text(item, "kind")).small().monospace());
                            ui.label(
                                RichText::new(format!(
                                    "{} | {} tok",
                                    text(item, "source"),
                                    item.get("tokens").and_then(Value::as_u64).unwrap_or(0)
                                ))
                                .small()
                                .weak(),
                            );
                        });
                        let signature = text(item, "signature");
                        if !signature.is_empty() {
                            ui.label(RichText::new(signature).monospace().small());
                        }
                        let note = text(item, "note");
                        if !note.is_empty() {
                            ui.label(RichText::new(note).small());
                        }
                    });
                ui.add_space(6.0);
            }
        });
    }

    fn render_pulse_statusline(
        &mut self,
        ui: &mut egui::Ui,
        snapshot: &Value,
        theme: &automata_ui::Theme,
    ) {
        let session = snapshot.get("session").unwrap_or(&Value::Null);
        let model = {
            let value = text(session, "model");
            if value.is_empty() { "default" } else { value }
        };
        let effort = {
            let value = snapshot
                .get("effort")
                .and_then(|effort| effort.get("level"))
                .and_then(Value::as_str)
                .unwrap_or("");
            if value.is_empty() { "auto" } else { value }
        };
        let workspace = {
            let value = snapshot
                .get("workspace")
                .and_then(|workspace| workspace.get("name"))
                .and_then(Value::as_str)
                .unwrap_or("");
            if value.is_empty() { "workspace" } else { value }
        };
        let branch = {
            let value = text(session, "branch");
            if value.is_empty() { "main" } else { value }
        };
        let context = snapshot.get("context").unwrap_or(&Value::Null);
        let percent = context
            .get("percent")
            .and_then(Value::as_u64)
            .map_or_else(|| String::from("--"), |value| format!("{value}%"));
        let used = context.get("used").and_then(Value::as_u64).unwrap_or(0);
        let window = context.get("window").and_then(Value::as_u64).unwrap_or(0);
        let agents = snapshot
            .get("subagents")
            .and_then(Value::as_array)
            .map_or(0, Vec::len);
        let title = text(session, "title").to_owned();
        let accent = tokens::colour(theme, "accent");
        let link = tokens::colour(theme, "link");
        let mut go_subagents = false;
        let mut go_debug = false;
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("\u{03bb}").monospace().strong().color(accent));
            ui.label(RichText::new(model).monospace().small());
            ui.label(
                RichText::new(format!("effort {effort}"))
                    .monospace()
                    .small()
                    .weak(),
            );
            ui.label(
                RichText::new(format!("cwd {workspace}"))
                    .monospace()
                    .small()
                    .weak(),
            );
            ui.label(
                RichText::new(format!("git {branch}"))
                    .monospace()
                    .small()
                    .color(link),
            );
            ui.label(
                RichText::new(if window > 0 {
                    format!("ctx {percent} | {used}/{window}")
                } else {
                    format!("ctx {percent}")
                })
                .monospace()
                .small()
                .color(accent),
            );
            if agents > 0 && ui.small_button(format!("{agents} subagents")).clicked() {
                go_subagents = true;
            }
            if ui.small_button("Debug raw").clicked() {
                go_debug = true;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(RichText::new(title).small().weak());
            });
        });
        if go_subagents {
            self.workspace_view = String::from("subagents");
        }
        if go_debug {
            self.workspace_view = String::from("debug");
        }
    }

    fn render_pulse_welcome(
        ui: &mut egui::Ui,
        snapshot: &Value,
        theme: &automata_ui::Theme,
    ) -> Option<String> {
        let session = snapshot.get("session").unwrap_or(&Value::Null);
        let model = text(session, "model");
        let effort = snapshot
            .get("effort")
            .and_then(|effort| effort.get("level"))
            .and_then(Value::as_str)
            .unwrap_or("default");
        let workspace = snapshot
            .get("workspace")
            .and_then(|workspace| workspace.get("name"))
            .and_then(Value::as_str)
            .unwrap_or("workspace");
        let branch = {
            let value = text(session, "branch");
            if value.is_empty() { "main" } else { value }
        };
        let context = snapshot.get("context").unwrap_or(&Value::Null);
        let ctx_label = context
            .get("percent")
            .and_then(Value::as_u64)
            .map_or_else(|| String::from("ctx --"), |value| format!("ctx {value}%"));
        let accent = tokens::colour(theme, "accent");
        let border = tokens::colour(theme, "border");
        let surface = tokens::colour(theme, "surface");
        let weak = tokens::colour(theme, "muted");
        let mut clicked: Option<String> = None;
        ui.add_space(12.0);
        egui::Frame::group(ui.style())
            .fill(surface)
            .stroke(egui::Stroke::new(1.0, border))
            .inner_margin(18.0)
            .show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("\u{03bb}").size(52.0).strong().color(accent));
                    ui.label(RichText::new("automata").size(21.0).strong());
                    ui.label(
                        RichText::new(
                            "Minimal agent surface. One inset panel, live state, nothing hidden.",
                        )
                        .small()
                        .color(weak),
                    );
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        for chip in [
                            format!("{model} / {effort}"),
                            workspace.to_owned(),
                            branch.to_owned(),
                            ctx_label.clone(),
                        ] {
                            ui.label(RichText::new(chip).monospace().small().color(weak));
                        }
                    });
                });
                ui.add_space(12.0);
                ui.columns(2, |columns| {
                    columns[0].label(RichText::new("KEYS").monospace().size(10.0).weak());
                    for (key, label) in [
                        ("Ctrl K", "Commands and styles"),
                        ("Alt 1..7", "Workspace views"),
                        ("Enter", "Send prompt"),
                        ("Shift Enter", "New line"),
                        ("F1", "Keyboard help"),
                    ] {
                        columns[0].horizontal(|ui| {
                            ui.label(
                                RichText::new(key)
                                    .monospace()
                                    .small()
                                    .strong()
                                    .color(accent),
                            );
                            ui.label(RichText::new(label).small().color(weak));
                        });
                    }
                    columns[1].label(
                        RichText::new("RECENT SESSIONS")
                            .monospace()
                            .size(10.0)
                            .weak(),
                    );
                    if let Some(sessions) = snapshot.get("sessions").and_then(Value::as_array) {
                        let mut shown = 0;
                        for item in sessions {
                            if shown >= 4 {
                                break;
                            }
                            if item.get("active").and_then(Value::as_bool).unwrap_or(false) {
                                continue;
                            }
                            shown += 1;
                            let id = text(item, "id").to_owned();
                            let title = text(item, "title");
                            let cells = item.get("cells").and_then(Value::as_u64).unwrap_or(0);
                            if columns[1]
                                .add(
                                    egui::Button::new(format!("{title}  |  {cells} cells"))
                                        .frame(false),
                                )
                                .clicked()
                            {
                                clicked = Some(id);
                            }
                        }
                        if shown == 0 {
                            columns[1]
                                .label(RichText::new("No other sessions yet.").small().color(weak));
                        }
                    }
                });
            });
        clicked
    }

    fn render_subagents_workspace(
        &mut self,
        ui: &mut egui::Ui,
        snapshot: &Value,
        theme: &automata_ui::Theme,
    ) {
        Self::render_workspace_heading(
            ui,
            theme,
            "Agent Hub",
            "Live subagent roster, focused inspector and activity log. Select an agent to inspect its state, tools, finding and trace.",
        );
        let items = snapshot
            .get("subagents")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let needle = self.subagent_filter.trim().to_lowercase();
        let visible: Vec<usize> = items
            .iter()
            .enumerate()
            .filter(|(_, item)| {
                needle.is_empty()
                    || text(item, "task").to_lowercase().contains(&needle)
                    || text(item, "id").to_lowercase().contains(&needle)
                    || text(item, "model").to_lowercase().contains(&needle)
                    || text(item, "status").to_lowercase().contains(&needle)
                    || text(item, "finding").to_lowercase().contains(&needle)
                    || text(item, "activity").to_lowercase().contains(&needle)
            })
            .map(|(index, _)| index)
            .collect();
        let running = items
            .iter()
            .filter(|item| matches!(text(item, "status"), "running" | "streaming" | "queued"))
            .count();
        let errors = items
            .iter()
            .filter(|item| {
                matches!(
                    text(item, "status"),
                    "error" | "failed" | "stopped" | "aborted"
                )
            })
            .count();
        let total_tokens: u64 = items
            .iter()
            .map(|item| item.get("tokens").and_then(Value::as_u64).unwrap_or(0))
            .sum();
        let mut current = self.subagent_selected;
        if !visible.contains(&current) {
            current = visible.first().copied().unwrap_or(0);
        }
        let mut chosen: Option<usize> = None;
        let mut go_debug = false;
        let accent = tokens::colour(theme, "accent");
        let weak = tokens::colour(theme, "muted");
        let surface = tokens::colour(theme, "surface");
        let raised = tokens::colour(theme, "surface_raised");
        let border = tokens::colour(theme, "border");
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(format!("{running} live"))
                        .monospace()
                        .small()
                        .color(tokens::colour(theme, "success")),
                );
                ui.label(
                    RichText::new(format!(
                        "{} done",
                        items.len().saturating_sub(running + errors)
                    ))
                    .monospace()
                    .small()
                    .color(weak),
                );
                ui.label(
                    RichText::new(format!("{errors} failed"))
                        .monospace()
                        .small()
                        .color(if errors > 0 {
                            tokens::colour(theme, "danger")
                        } else {
                            weak
                        }),
                );
                ui.label(
                    RichText::new(format!("{total_tokens} tokens"))
                        .monospace()
                        .small()
                        .color(weak),
                );
                ui.add(
                    egui::TextEdit::singleline(&mut self.subagent_filter)
                        .id(egui::Id::unique("gui-subagent-filter"))
                        .hint_text("Filter agents or activity")
                        .desired_width(230.0),
                );
                if ui.small_button("Debug raw").clicked() {
                    go_debug = true;
                }
            });
            ui.add_space(6.0);
            if visible.is_empty() {
                ui.label(
                    RichText::new("No subagents match or no subagent runs yet.")
                        .small()
                        .color(weak),
                );
                return;
            }
            ui.columns(2, |columns| {
                columns[0].label(RichText::new("ROSTER").monospace().size(10.0).color(weak));
                for &index in &visible {
                    let item = &items[index];
                    let status = text(item, "status");
                    let task = text(item, "task");
                    let model = text(item, "model");
                    let activity = text(item, "activity");
                    let tokens = item.get("tokens").and_then(Value::as_u64).unwrap_or(0);
                    let label = format!(
                        "{task}\n{status} | {model} | {tokens} tok\n{}",
                        if activity.is_empty() {
                            text(item, "id")
                        } else {
                            activity
                        }
                    );
                    let selected = index == current;
                    let response =
                        columns[0].selectable_label(selected, RichText::new(label).small());
                    if response.clicked() {
                        chosen = Some(index);
                    }
                }
                columns[1].label(
                    RichText::new("INSPECTOR")
                        .monospace()
                        .size(10.0)
                        .color(weak),
                );
                if let Some(item) = items.get(current) {
                    let status = text(item, "status");
                    let status_colour = match status {
                        "running" | "streaming" | "queued" => tokens::colour(theme, "success"),
                        "error" | "failed" | "stopped" | "aborted" => {
                            tokens::colour(theme, "danger")
                        }
                        "complete" | "done" | "ok" => accent,
                        _ => weak,
                    };
                    egui::Frame::group(columns[1].style())
                        .fill(raised)
                        .stroke(egui::Stroke::new(1.0, border))
                        .inner_margin(12.0)
                        .show(&mut columns[1], |ui| {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(RichText::new(text(item, "task")).strong());
                                ui.label(
                                    RichText::new(status)
                                        .small()
                                        .monospace()
                                        .color(status_colour),
                                );
                            });
                            ui.label(
                                RichText::new(format!(
                                    "{} | {} | {} tok | {}",
                                    text(item, "model"),
                                    text(item, "effort"),
                                    item.get("tokens").and_then(Value::as_u64).unwrap_or(0),
                                    if item
                                        .get("read_only")
                                        .and_then(Value::as_bool)
                                        .unwrap_or(false)
                                    {
                                        "read-only"
                                    } else {
                                        "read-write"
                                    }
                                ))
                                .small()
                                .monospace()
                                .color(weak),
                            );
                            if let Some(tools) = item.get("tools").and_then(Value::as_array) {
                                let names = tools
                                    .iter()
                                    .filter_map(Value::as_str)
                                    .collect::<Vec<_>>()
                                    .join(", ");
                                ui.label(
                                    RichText::new(format!("tools: {names}"))
                                        .small()
                                        .monospace()
                                        .color(weak),
                                );
                            }
                            let finding = text(item, "finding");
                            if !finding.is_empty() {
                                ui.separator();
                                ui.label(
                                    RichText::new("LATEST FINDING")
                                        .monospace()
                                        .size(9.5)
                                        .color(weak),
                                );
                                ui.label(RichText::new(finding).small());
                            }
                            if let Some(trace) = item.get("trace").and_then(Value::as_array) {
                                egui::CollapsingHeader::new("Trace")
                                    .default_open(true)
                                    .show(ui, |ui| {
                                        for line in trace.iter().filter_map(Value::as_str) {
                                            ui.monospace(RichText::new(line).small());
                                        }
                                    });
                            }
                        });
                }
            });
            ui.add_space(8.0);
            egui::CollapsingHeader::new("Activity")
                .default_open(true)
                .show(ui, |ui| {
                    egui::Frame::group(ui.style())
                        .fill(surface)
                        .stroke(egui::Stroke::new(1.0, border))
                        .inner_margin(10.0)
                        .show(ui, |ui| {
                            for &index in &visible {
                                let item = &items[index];
                                let task = text(item, "task");
                                let status = text(item, "status");
                                let detail = {
                                    let finding = text(item, "finding");
                                    if finding.is_empty() {
                                        text(item, "activity")
                                    } else {
                                        finding
                                    }
                                };
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(RichText::new(status).monospace().small().color(weak));
                                    ui.label(RichText::new(task).small().strong());
                                    ui.label(RichText::new(detail).small().color(weak));
                                });
                            }
                        });
                });
        });
        self.subagent_selected = chosen.unwrap_or(current);
        if go_debug {
            self.workspace_view = String::from("debug");
        }
    }

    fn render_debug_workspace(ui: &mut egui::Ui, snapshot: &Value) {
        ui.heading("Debug raw");
        ui.label(
            RichText::new("Low-level session snapshot fields for diagnostics; not a task view.")
                .small()
                .weak(),
        );
        let pretty = serde_json::to_string_pretty(snapshot).unwrap_or_default();
        let capped = gui_sanitize_text(&pretty, 60_000);
        egui::ScrollArea::both().show(ui, |ui| {
            ui.monospace(capped);
        });
    }

    fn render_show_markdown_gui(ui: &mut egui::Ui, source: &str, theme: &automata_ui::Theme) {
        let accent = tokens::colour(theme, "accent");
        for line in source.lines() {
            let rendered = automata_ui::math::render_math_in_text(line);
            let trimmed = rendered.trim();
            if trimmed.is_empty() {
                ui.add_space(4.0);
                continue;
            }
            let cleaned = trimmed.replace("**", "").replace('\u{0060}', "");
            if let Some(heading) = cleaned.strip_prefix("## ") {
                ui.label(RichText::new(heading).size(16.0).strong());
            } else if let Some(heading) = cleaned.strip_prefix("# ") {
                ui.label(RichText::new(heading).size(18.0).strong());
            } else if let Some(item) = cleaned.strip_prefix("- ") {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("-").color(accent));
                    ui.add(egui::Label::new(RichText::new(item).size(13.0)).wrap());
                });
            } else {
                ui.add(egui::Label::new(RichText::new(cleaned).size(13.0)).wrap());
            }
        }
    }

    fn render_show_code_gui(
        ui: &mut egui::Ui,
        source: &str,
        theme: &automata_ui::Theme,
        accent: bool,
    ) {
        let bg = tokens::colour(theme, "bg");
        let text_colour = if accent {
            tokens::colour(theme, "accent")
        } else {
            tokens::colour(theme, "text")
        };
        egui::Frame::group(ui.style())
            .fill(bg)
            .inner_margin(8.0)
            .show(ui, |ui| {
                if accent {
                    ui.vertical_centered(|ui| {
                        for line in source.lines() {
                            ui.label(RichText::new(line).monospace().color(text_colour));
                        }
                    });
                } else {
                    for line in source.lines() {
                        ui.add(
                            egui::Label::new(RichText::new(line).monospace().color(text_colour))
                                .wrap(),
                        );
                    }
                }
            });
    }

    fn render_show_diff_gui(ui: &mut egui::Ui, value: &Value, theme: &automata_ui::Theme) {
        let bg = tokens::colour(theme, "bg");
        let add = tokens::colour(theme, "diff-add");
        let remove = tokens::colour(theme, "diff-remove");
        let muted = tokens::colour(theme, "muted");
        egui::Frame::group(ui.style())
            .fill(bg)
            .inner_margin(8.0)
            .show(ui, |ui| {
                if let Some(hunks) = value.get("hunks").and_then(Value::as_array) {
                    for hunk in hunks {
                        let line_no = hunk.get("line").and_then(Value::as_u64).unwrap_or(0);
                        ui.label(
                            RichText::new(format!("@@ {line_no} @@"))
                                .monospace()
                                .small()
                                .color(muted),
                        );
                        if let Some(removed) = hunk.get("removed").and_then(Value::as_array) {
                            for line in removed.iter().filter_map(Value::as_str) {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(format!("- {line}"))
                                            .monospace()
                                            .color(remove),
                                    )
                                    .wrap(),
                                );
                            }
                        }
                        if let Some(added) = hunk.get("added").and_then(Value::as_array) {
                            for line in added.iter().filter_map(Value::as_str) {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(format!("+ {line}")).monospace().color(add),
                                    )
                                    .wrap(),
                                );
                            }
                        }
                    }
                }
            });
    }

    fn render_show_table_gui(
        ui: &mut egui::Ui,
        block_id: &str,
        value: &Value,
        theme: &automata_ui::Theme,
    ) {
        let headers: Vec<String> = value
            .get("headers")
            .and_then(Value::as_array)
            .map(|items| items.iter().map(show_cell_text).collect())
            .unwrap_or_default();
        let rows: Vec<Vec<String>> = value
            .get("rows")
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(Value::as_array)
                    .map(|cells| cells.iter().map(show_cell_text).collect())
                    .collect()
            })
            .unwrap_or_default();
        let accent = tokens::colour(theme, "accent");
        let muted = tokens::colour(theme, "muted");
        egui::Frame::group(ui.style())
            .fill(tokens::colour(theme, "bg"))
            .inner_margin(8.0)
            .show(ui, |ui| {
                egui::Grid::new(("gui-show-table", block_id))
                    .num_columns(
                        headers
                            .len()
                            .max(rows.iter().map(Vec::len).max().unwrap_or(1))
                            .max(1),
                    )
                    .striped(true)
                    .spacing([14.0, 4.0])
                    .show(ui, |ui| {
                        if !headers.is_empty() {
                            for header in &headers {
                                ui.label(
                                    RichText::new(header.to_uppercase())
                                        .monospace()
                                        .small()
                                        .strong()
                                        .color(accent),
                                );
                            }
                            ui.end_row();
                        }
                        for row in &rows {
                            for cell in row {
                                ui.label(RichText::new(cell).monospace().size(12.0));
                            }
                            ui.end_row();
                        }
                    });
                if headers.is_empty() && rows.is_empty() {
                    ui.label(RichText::new("Empty table").small().color(muted));
                }
            });
    }

    fn render_show_tree_gui(
        ui: &mut egui::Ui,
        block_id: &str,
        value: &Value,
        theme: &automata_ui::Theme,
    ) {
        let nodes = value
            .get("nodes")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let accent = tokens::colour(theme, "accent");
        let muted = tokens::colour(theme, "muted");
        let warning = tokens::colour(theme, "warning");
        let success = tokens::colour(theme, "success");
        let danger = tokens::colour(theme, "danger");
        let add = tokens::colour(theme, "diff-add");
        let remove = tokens::colour(theme, "diff-remove");
        egui::Frame::group(ui.style())
            .fill(tokens::colour(theme, "bg"))
            .inner_margin(8.0)
            .show(ui, |ui| {
                let root = text(value, "root");
                if !root.is_empty() {
                    ui.label(RichText::new(root).monospace().strong().color(accent));
                }
                for (index, node) in nodes.iter().enumerate() {
                    let mut depth = 0usize;
                    let mut current = index;
                    let mut seen = std::collections::BTreeSet::new();
                    while seen.insert(current) && depth < 16 {
                        let parent = nodes
                            .get(current)
                            .and_then(|item| item.get("parent"))
                            .and_then(Value::as_u64)
                            .and_then(|parent| usize::try_from(parent).ok());
                        match parent {
                            Some(parent) if parent < nodes.len() && parent != current => {
                                depth += 1;
                                current = parent;
                            }
                            _ => break,
                        }
                    }
                    let path = text(node, "path");
                    let dir = node.get("dir").and_then(Value::as_bool).unwrap_or(false);
                    let status = text(node, "status");
                    let status_colour = match status {
                        "M" | "modified" => warning,
                        "A" | "added" | "??" => success,
                        "D" | "deleted" => danger,
                        _ if dir => accent,
                        _ => tokens::colour(theme, "text"),
                    };
                    let _ = block_id;
                    ui.horizontal_wrapped(|ui| {
                        ui.add_space(f32::from(u8::try_from(depth.min(24)).unwrap_or(24)) * 14.0);
                        ui.label(RichText::new("\u{251c}\u{2500}").monospace().color(muted));
                        let mut label = path.to_owned();
                        if dir && !label.ends_with('/') {
                            label.push('/');
                        }
                        ui.label(RichText::new(label).monospace().color(if dir {
                            accent
                        } else {
                            status_colour
                        }));
                        if !status.is_empty() {
                            ui.label(
                                RichText::new(status)
                                    .monospace()
                                    .small()
                                    .color(status_colour),
                            );
                        }
                        if let Some(added) = node.get("added").and_then(Value::as_u64) {
                            ui.label(
                                RichText::new(format!("+{added}"))
                                    .monospace()
                                    .small()
                                    .color(add),
                            );
                        }
                        if let Some(removed) = node.get("removed").and_then(Value::as_u64) {
                            ui.label(
                                RichText::new(format!("-{removed}"))
                                    .monospace()
                                    .small()
                                    .color(remove),
                            );
                        }
                    });
                }
            });
    }

    fn render_show_json_gui(ui: &mut egui::Ui, value: &Value, theme: &automata_ui::Theme) {
        let accent = tokens::colour(theme, "accent");
        let text_colour = tokens::colour(theme, "text");
        let pretty = serde_json::to_string_pretty(value).unwrap_or_default();
        egui::Frame::group(ui.style())
            .fill(tokens::colour(theme, "bg"))
            .inner_margin(8.0)
            .show(ui, |ui| {
                for line in pretty.lines() {
                    if let Some((key, rest)) = line.split_once(": ") {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 0.0;
                            ui.label(RichText::new(key).monospace().size(12.0).color(accent));
                            ui.label(RichText::new(": ").monospace().size(12.0));
                            ui.add(
                                egui::Label::new(
                                    RichText::new(rest)
                                        .monospace()
                                        .size(12.0)
                                        .color(text_colour),
                                )
                                .wrap(),
                            );
                        });
                    } else {
                        ui.label(
                            RichText::new(line)
                                .monospace()
                                .size(12.0)
                                .color(text_colour),
                        );
                    }
                }
            });
    }

    fn show_media_bytes(
        &self,
        source: &automata_ui::show_media::MediaSource,
    ) -> Result<Vec<u8>, String> {
        match source {
            automata_ui::show_media::MediaSource::Attachment(id) => {
                let value = self
                    .client
                    .action(&serde_json::json!({"type": "attachment_get", "id": id}))
                    .map_err(|error| format!("attachment load failed: {error}"))?;
                if let Some(error) = value.get("error").and_then(Value::as_str) {
                    return Err(format!("attachment load failed: {error}"));
                }
                let data = value
                    .get("data")
                    .and_then(Value::as_str)
                    .filter(|data| !data.is_empty())
                    .ok_or_else(|| String::from("attachment has no media data"))?;
                let bytes = gui_base64_decode(data);
                if bytes.len() > 25 * 1024 * 1024 {
                    return Err(String::from("attachment exceeds the 25 MiB limit"));
                }
                Ok(bytes)
            }
            automata_ui::show_media::MediaSource::Path(path) => {
                let root = std::env::current_dir()
                    .and_then(std::fs::canonicalize)
                    .map_err(|error| format!("workspace unavailable: {error}"))?;
                let candidate = std::fs::canonicalize(root.join(path))
                    .map_err(|_| format!("media path not found: {path}"))?;
                if !candidate.starts_with(&root) || !candidate.is_file() {
                    return Err(String::from("media path escapes the workspace"));
                }
                let metadata = std::fs::metadata(&candidate)
                    .map_err(|error| format!("media metadata failed: {error}"))?;
                if metadata.len() > 25 * 1024 * 1024 {
                    return Err(String::from("media file exceeds the 25 MiB limit"));
                }
                std::fs::read(&candidate).map_err(|error| format!("media read failed: {error}"))
            }
        }
    }

    fn render_show_image_bytes_gui(
        ui: &mut egui::Ui,
        block_id: &str,
        label: &str,
        bytes: &[u8],
    ) -> Result<(), String> {
        let decoded = image::load_from_memory(bytes)
            .map_err(|error| format!("image decode failed: {error}"))?;
        let rgba = decoded.to_rgba8();
        let (width_u32, height_u32) = rgba.dimensions();
        let width = usize::try_from(width_u32).unwrap_or(0);
        let height = usize::try_from(height_u32).unwrap_or(0);
        if width == 0 || height == 0 {
            return Err(String::from("image has zero dimensions"));
        }
        let color = egui::ColorImage::from_rgba_unmultiplied([width, height], rgba.as_raw());
        let texture = ui.ctx().load_texture_cached(
            format!("show-media-{block_id}-{label}"),
            egui::Id::unique(("show-media", block_id, label)),
            color,
            egui::TextureOptions::LINEAR,
        );
        let orig_w = f32::from(u16::try_from(width.min(8192)).unwrap_or(8192));
        let orig_h = f32::from(u16::try_from(height.min(8192)).unwrap_or(8192));
        let scale = (520.0 / orig_w).min(360.0 / orig_h).min(1.0);
        let size = egui::vec2((orig_w * scale).max(1.0), (orig_h * scale).max(1.0));
        ui.image(egui::load::SizedTexture::new(texture.id(), size));
        Ok(())
    }

    fn render_show_media_fallback(
        ui: &mut egui::Ui,
        fallback: &str,
        error: &str,
        theme: &automata_ui::Theme,
    ) {
        ui.monospace(fallback);
        ui.label(
            RichText::new(format!("Media unavailable: {error}"))
                .small()
                .color(tokens::colour(theme, "danger")),
        );
    }

    fn render_show_block(&self, ui: &mut egui::Ui, block: &Value, theme: &automata_ui::Theme) {
        let kind = {
            let kind = text(block, "show_kind");
            if kind.is_empty() { "plain" } else { kind }
        };
        let targets: Vec<&str> = block
            .get("targets")
            .and_then(Value::as_array)
            .map(|items| items.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        let to_context = targets.contains(&"context");
        let value = block.get("value").unwrap_or(&Value::Null);
        let fallback = text(block, "fallback");
        let label = block
            .get("context")
            .and_then(|context| context.get("label"))
            .and_then(Value::as_str)
            .unwrap_or("show");
        let keep = block
            .get("context")
            .and_then(|context| context.get("keep"))
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let accent = tokens::colour(theme, "accent");
        let muted = tokens::colour(theme, "muted");
        let border = tokens::colour(theme, "border");
        let surface = tokens::colour(theme, "surface");
        let block_id = text(block, "id");
        let detail = match kind {
            "diff" => {
                let path = value.get("path").and_then(Value::as_str).unwrap_or("");
                let mut adds = 0usize;
                let mut rems = 0usize;
                if let Some(hunks) = value.get("hunks").and_then(Value::as_array) {
                    for hunk in hunks {
                        adds += hunk
                            .get("added")
                            .and_then(Value::as_array)
                            .map_or(0, Vec::len);
                        rems += hunk
                            .get("removed")
                            .and_then(Value::as_array)
                            .map_or(0, Vec::len);
                    }
                }
                format!("{path} | +{adds} -{rems}")
            }
            "table" => {
                let cols = value
                    .get("headers")
                    .and_then(Value::as_array)
                    .map_or(0, Vec::len)
                    .max(
                        value
                            .get("rows")
                            .and_then(Value::as_array)
                            .map(|rows| {
                                rows.iter()
                                    .filter_map(Value::as_array)
                                    .map(Vec::len)
                                    .max()
                                    .unwrap_or(0)
                            })
                            .unwrap_or(0),
                    );
                let rows = value
                    .get("rows")
                    .and_then(Value::as_array)
                    .map_or(0, Vec::len);
                format!("{cols} cols | {rows} rows")
            }
            "tree" => format!(
                "{} | {} nodes",
                text(value, "root"),
                value
                    .get("nodes")
                    .and_then(Value::as_array)
                    .map_or(0, Vec::len)
            ),
            "json" => format!("{} keys", value.as_object().map_or(0, serde_json::Map::len)),
            "log" => format!(
                "{} lines",
                value
                    .get("lines")
                    .and_then(Value::as_array)
                    .map_or_else(|| fallback.lines().count(), Vec::len)
            ),
            "code" => format!(
                "{} lines",
                value.as_str().unwrap_or(fallback).lines().count()
            ),
            "image" => match automata_ui::show_media::parse_image(value) {
                Ok(image) => {
                    let mut detail = image.mime.clone();
                    if let (Some(width), Some(height)) = (image.width, image.height) {
                        detail.push_str(&format!(" | {width}x{height}"));
                    }
                    detail
                }
                Err(_) => String::from("invalid"),
            },
            "video" => match automata_ui::show_media::parse_video(value) {
                Ok(video) => {
                    let mut detail = video.mime.clone();
                    if let Some(duration) = video.duration_ms {
                        detail.push_str(&format!(" | {duration} ms"));
                    }
                    detail
                }
                Err(_) => String::from("invalid"),
            },
            _ => String::new(),
        };
        egui::Frame::group(ui.style())
            .fill(surface)
            .stroke(egui::Stroke::new(1.0, border))
            .inner_margin(12.0)
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new("SHOW")
                            .monospace()
                            .small()
                            .strong()
                            .color(accent),
                    );
                    ui.label(
                        RichText::new(kind)
                            .monospace()
                            .small()
                            .background_color(tokens::colour(theme, "bg"))
                            .color(tokens::colour(theme, "text")),
                    );
                    if !detail.is_empty() {
                        ui.label(RichText::new(detail).monospace().small().color(muted));
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        for target in &targets {
                            let colour = if *target == "context" { accent } else { muted };
                            ui.label(RichText::new(format!("to {target}")).small().color(colour));
                        }
                    });
                });
                ui.add_space(4.0);
                match kind {
                    "markdown" => {
                        Self::render_show_markdown_gui(
                            ui,
                            value.as_str().unwrap_or(fallback),
                            theme,
                        );
                    }
                    "code" | "plain" => {
                        Self::render_show_code_gui(
                            ui,
                            value.as_str().unwrap_or(fallback),
                            theme,
                            false,
                        );
                    }
                    "latex" => {
                        let rendered =
                            automata_ui::math::render_latex(value.as_str().unwrap_or(fallback));
                        Self::render_show_code_gui(ui, &rendered, theme, true);
                    }
                    "image" => match automata_ui::show_media::parse_image(value) {
                        Ok(image) => match self.show_media_bytes(&image.source) {
                            Ok(bytes) => {
                                if Self::render_show_image_bytes_gui(ui, block_id, "image", &bytes)
                                    .is_err()
                                {
                                    Self::render_show_media_fallback(
                                        ui,
                                        fallback,
                                        "image could not be decoded",
                                        theme,
                                    );
                                }
                                if !image.alt.is_empty() {
                                    ui.label(RichText::new(&image.alt).small().color(muted));
                                }
                                if !image.caption.is_empty() {
                                    ui.label(&image.caption);
                                }
                                ui.label(
                                    RichText::new(format!(
                                        "{} | {}",
                                        image.source.label(),
                                        image.mime
                                    ))
                                    .small()
                                    .color(muted),
                                );
                            }
                            Err(error) => {
                                Self::render_show_media_fallback(ui, fallback, &error, theme);
                            }
                        },
                        Err(error) => {
                            Self::render_show_media_fallback(ui, fallback, &error, theme);
                        }
                    },
                    "video" => match automata_ui::show_media::parse_video(value) {
                        Ok(video) => {
                            if let Some(poster) = &video.poster {
                                match self.show_media_bytes(poster) {
                                    Ok(bytes) => {
                                        if Self::render_show_image_bytes_gui(
                                            ui, block_id, "poster", &bytes,
                                        )
                                        .is_err()
                                        {
                                            ui.label(
                                                RichText::new("Video poster could not be decoded")
                                                    .small()
                                                    .color(muted),
                                            );
                                        }
                                    }
                                    Err(error) => {
                                        ui.label(
                                            RichText::new(format!(
                                                "Video poster unavailable: {error}"
                                            ))
                                            .small()
                                            .color(muted),
                                        );
                                    }
                                }
                            }
                            if !video.poster_alt.is_empty() {
                                ui.label(RichText::new(&video.poster_alt).small().color(muted));
                            }
                            if !video.caption.is_empty() {
                                ui.label(&video.caption);
                            }
                            ui.label(
                                RichText::new(format!("{} | {}", video.source.label(), video.mime))
                                    .small()
                                    .color(muted),
                            );
                            ui.label(
                                RichText::new(
                                    "Use the Web view or an external player for video playback.",
                                )
                                .small()
                                .color(muted),
                            );
                        }
                        Err(error) => {
                            Self::render_show_media_fallback(ui, fallback, &error, theme);
                        }
                    },
                    "diff" => Self::render_show_diff_gui(ui, value, theme),
                    "table" => Self::render_show_table_gui(ui, block_id, value, theme),
                    "tree" => Self::render_show_tree_gui(ui, block_id, value, theme),
                    "json" => Self::render_show_json_gui(ui, value, theme),
                    "log" => {
                        let lines: Vec<String> = value
                            .get("lines")
                            .and_then(Value::as_array)
                            .map(|items| {
                                items
                                    .iter()
                                    .filter_map(Value::as_str)
                                    .map(str::to_owned)
                                    .collect()
                            })
                            .unwrap_or_else(|| fallback.lines().map(str::to_owned).collect());
                        egui::Frame::group(ui.style())
                            .fill(tokens::colour(theme, "bg"))
                            .inner_margin(8.0)
                            .show(ui, |ui| {
                                for (index, line) in lines.iter().enumerate() {
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(format!("{:>3}", index + 1))
                                                .monospace()
                                                .small()
                                                .color(tokens::colour(theme, "faint")),
                                        );
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(line).monospace().size(12.0),
                                            )
                                            .wrap(),
                                        );
                                    });
                                }
                            });
                    }
                    _ => {
                        Self::render_show_code_gui(ui, fallback, theme, false);
                    }
                }
                if to_context {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(format!(
                            "context [{label}] | {kind} | {} chars{}",
                            fallback.chars().count(),
                            if keep { " | keep" } else { "" }
                        ))
                        .monospace()
                        .small()
                        .color(muted),
                    );
                }
            });
    }

    fn render_block(
        &mut self,
        ui: &mut egui::Ui,
        block: &Value,
        index: usize,
        observer: bool,
        theme: &automata_ui::Theme,
    ) {
        if text(block, "type") == "permission"
            && text(block, "action") != "operator.ask"
            && text(block, "state") != "pending"
        {
            return;
        }
        match text(block, "type") {
            "user" => {
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    ui.label(RichText::new("YOU").small().weak());
                    ui.label(text(block, "text"));
                });
            }
            "system" => {
                let kind = text(block, "system_kind");
                let title = text(block, "title");
                let summary = text(block, "summary");
                let summary = if summary.is_empty() {
                    text(block, "text").lines().next().unwrap_or("").to_owned()
                } else {
                    summary.to_owned()
                };
                let heading = if title.is_empty() {
                    format!("System {kind}  {summary}")
                } else {
                    format!("System {kind} {title}  {summary}")
                };
                ui.collapsing(heading, |ui| {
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
                            let rendered = automata_ui::math::render_math_in_text(line);
                            let line = rendered.trim();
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
                        let rendered = automata_ui::math::render_math_in_text(line);
                        let line = rendered.trim();
                        if !line.is_empty() {
                            ui.label(line.replace("**", "").replace('`', ""));
                        }
                    }
                    ui.label(RichText::new("Closing").small().strong());
                    for line in text(block, "summary").lines() {
                        let rendered = automata_ui::math::render_math_in_text(line);
                        let line = rendered.trim();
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
                let key = gui_cell_key(block);
                let default_open = gui_cell_default_open(block);
                let expanded = self.cell_is_expanded(&key, default_open);
                let state_label = match state {
                    "error" => "FAILED",
                    "cancelled" => "CANCELLED",
                    "running" => "RUNNING",
                    _ => "DONE",
                };
                let summary = gui_cell_summary(block);
                let annotations: Vec<&str> = block
                    .get("annotations")
                    .and_then(Value::as_array)
                    .map(|items| items.iter().filter_map(Value::as_str).collect())
                    .unwrap_or_default();
                let has_body = !text(block, "code").is_empty()
                    || !text(block, "stdout").is_empty()
                    || !text(block, "result").is_empty()
                    || !text(block, "traceback").is_empty()
                    || !annotations.is_empty();
                let marker = if expanded { "v" } else { ">" };
                let header_text = if summary.is_empty() {
                    format!("{marker} REPL cell {n} | {state_label}")
                } else {
                    format!("{marker} REPL cell {n} | {state_label} | {summary}")
                };
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        if has_body {
                            if ui
                                .button(RichText::new(header_text.clone()).monospace().small())
                                .clicked()
                            {
                                self.toggle_cell(&key, default_open);
                            }
                        } else {
                            ui.label(RichText::new(header_text).monospace().small());
                        }
                        if let Some(of) = block.get("rerun_of").and_then(Value::as_u64) {
                            ui.label(RichText::new(format!("rerun of cell {of}")).small().weak());
                        }
                        if state == "ok" && !observer && ui.button("Rerun").clicked() {
                            self.act(serde_json::json!({"type": "rerun", "cell": n}));
                        }
                    });
                    if expanded {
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
                        if !annotations.is_empty() {
                            ui.label(
                                RichText::new(format!("annotations: {}", annotations.join(", ")))
                                    .small()
                                    .weak(),
                            );
                        }
                        if !text(block, "traceback").is_empty() {
                            ui.separator();
                            ui.monospace(text(block, "traceback"));
                        }
                    } else if state == "running" && !text(block, "stdout").trim().is_empty() {
                        ui.label(RichText::new("Live output").small().weak());
                        ui.monospace(gui_cell_live_tail(block));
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
                        if state == "pending" && !observer {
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
                        let heading = "Permission pending";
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
                        if state == "pending" && !observer {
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
            "show" => {
                self.render_show_block(ui, block, theme);
            }
            _ => {
                ui.label(text(block, "text"));
            }
        }
        let kind = text(block, "type");
        if matches!(kind, "user" | "say" | "closing" | "thought" | "system")
            && !text(block, "id").is_empty()
        {
            ui.horizontal(|ui| {
                ui.label(RichText::new(text(block, "id")).small().weak());
                if !observer && ui.button("Rewind message").clicked() {
                    self.request_rewind(index, gui_block_preview(block));
                }
            });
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
    use super::{
        AutomataGui, document_role_colour, gui_attachment_preview, gui_base64_decode,
        gui_base64_encode, gui_block_matches, gui_cell_default_open, gui_cell_key,
        gui_cell_summary, gui_draft_attachment_ids, gui_remove_attachment_mention,
        gui_resolved_theme, gui_snapshot_cell_states, gui_style_choices, gui_style_theme,
        plugin_security_labels, terminal_view_lines, text, tokens,
    };
    use eframe::egui::{Color32, Visuals};
    use serde_json::json;

    #[test]
    fn style_choices_merge_builtins_with_plugin_catalog() {
        let snapshot = json!({
            "plugin_control": {
                "styles": [
                    {"name": "atrium", "label": "Atrium"},
                    {"name": "custom-soft", "label": "Custom Soft"}
                ]
            }
        });
        let choices = gui_style_choices(&snapshot);
        for name in [
            "loom",
            "folio",
            "signal",
            "atrium",
            "foundry",
            "nocturne",
            "pulse",
            "custom-soft",
        ] {
            assert!(
                choices.iter().any(|(item, _)| item == name),
                "missing style {name}: {choices:?}"
            );
        }
        assert_eq!(
            choices
                .iter()
                .find(|(item, _)| item == "custom-soft")
                .map(|(_, label)| label.as_str()),
            Some("Custom Soft")
        );
        assert_eq!(gui_style_theme("atrium"), Some("catppuccin-latte"));
        assert_eq!(gui_style_theme("foundry"), Some("ember"));
        assert_eq!(gui_style_theme("nocturne"), Some("rose-pine"));
        assert_eq!(gui_style_theme("pulse"), Some("signal"));
        let pulse = gui_resolved_theme(&json!({"style": "pulse", "theme": "signal"}));
        assert_eq!(pulse.name, "pulse");
        assert_eq!(pulse.tokens.accent, "#5ad8e6");
        assert_eq!(pulse.tokens.link, "#f068c8");
    }

    #[test]
    fn status_labels_cover_every_ui_state() {
        let theme = tokens::default_theme();
        for (state, expected) in [
            ("streaming", "Streaming"),
            ("permission", "Permission"),
            ("idle", "Idle"),
            ("stopped", "Stopped"),
            ("error", "Error"),
            ("complete", "Complete"),
        ] {
            assert_eq!(tokens::status_label(&theme, state).0, expected);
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

    #[test]
    fn base64_and_attachment_preview_round_trip_and_bound_output() {
        let encoded = gui_base64_encode(
            b"hello attachment
line two
",
        );
        assert_eq!(encoded, "aGVsbG8gYXR0YWNobWVudApsaW5lIHR3bwo=");
        assert_eq!(
            gui_base64_decode(&encoded),
            b"hello attachment
line two
"
        );
        let preview = gui_attachment_preview(
            "note.txt",
            b"hello attachment
line two
",
        );
        assert!(preview.contains("note.txt (26 bytes)"), "{preview}");
        assert!(preview.contains("hello attachment"), "{preview}");
        let binary = gui_attachment_preview("blob.bin", &[0xff, 0x00, 0x10]);
        assert!(binary.contains("ff 00 10"), "{binary}");
    }

    #[test]
    fn draft_attachment_mentions_parse_and_remove_one_at_a_time() {
        let draft = "check @attachment:att-1 (a.txt) and @attachment:att-2 (b.txt) ";
        assert_eq!(
            gui_draft_attachment_ids(draft),
            vec![String::from("att-1"), String::from("att-2")]
        );
        let removed = gui_remove_attachment_mention(draft, "att-1");
        assert!(!removed.contains("att-1"), "{removed}");
        assert!(removed.contains("att-2"), "{removed}");
    }

    #[test]
    fn terminal_view_lines_render_states_semantics_observer_and_unknown_fallback() {
        let snapshot = json!({
            "read_only": true,
            "observer": true,
            "terminals": [{
                "id": "main", "purpose": "primary python", "state": "running",
                "read_only": true, "unread": 1,
                "tools_executed": ["automata.terminal.run", "automata.fs.edit"],
                "events": [
                    {"kind": "run_started", "payload": {"run_id": "main-run-1", "text": "print('x')"}},
                    {"kind": "output_delta", "payload": {"text": "\u{1b}[31mx\u{1b}[0m"}},
                    {"kind": "semantic_cell", "payload": {"cell": "diff", "path": "note.py", "diff": "-old\n+new"}},
                    {"kind": "mystery", "payload": {"text": "unknown fallback"}}
                ]
            }]
        });
        let lines = terminal_view_lines(&snapshot).join("\n");
        assert!(lines.contains("OBSERVER"), "{lines}");
        assert!(
            lines.contains("[main] primary python · running · 1 unread · READ-ONLY"),
            "{lines}"
        );
        assert!(
            lines.contains("REPL-Tools: automata.terminal.run, automata.fs.edit"),
            "{lines}"
        );
        assert!(lines.contains("diff note.py"), "{lines}");
        assert!(lines.contains("+new"), "{lines}");
        assert!(lines.contains("unknown fallback"), "{lines}");
        assert!(!lines.contains('\u{1b}'), "{lines}");
    }

    #[test]
    fn transcript_search_matches_nested_fields_and_rejects_unrelated_text() {
        let block = json!({
            "type": "cell",
            "id": "cell-0",
            "code": "feed(chunk)",
            "stdout": "closed and valid",
            "annotations": ["commit_ready"]
        });
        assert!(gui_block_matches(&block, ""));
        assert!(gui_block_matches(&block, "feed(chunk)"));
        assert!(gui_block_matches(&block, "commit_ready"));
        assert!(!gui_block_matches(&block, "unrelated"));
    }
    #[test]
    fn terminal_view_lines_include_switcher_replay_journal_and_bounds() {
        let snapshot = json!({
            "revision": 4,
            "session": {"id": "chat", "title": "Terminal"},
            "terminals": [
                {
                    "id": "main", "purpose": "primary python", "state": "idle",
                    "read_only": false, "unread": 2,
                    "tools_executed": ["automata.terminal.run", "automata.fs.edit"],
                    "events": [
                        {"seq": 1, "cursor": "c0:1", "run_id": "main-run-1", "kind": "run_started", "payload": {"run_id": "main-run-1", "text": "print('a')", "state": "ok", "cell_index": 0, "generation": "gen-a"}},
                        {"seq": 2, "cursor": "c0:2", "run_id": "main-run-1", "kind": "output_delta", "payload": {"text": "a\n", "generation": "gen-a"}},
                        {"seq": 3, "cursor": "c0:3", "run_id": "main-run-1", "kind": "semantic_cell", "payload": {"cell": "diff", "path": "note.py", "summary": "Edited", "diff": "-old\n+new"}},
                        {"seq": 4, "cursor": "c0:4", "run_id": "main-run-1", "kind": "semantic_cell", "payload": {"cell": "table", "columns": ["a", "b"], "rows": [["1", "2"]]}},
                        {"seq": 5, "cursor": "c0:5", "run_id": "main-run-1", "kind": "semantic_cell", "payload": {"cell": "markdown", "text": "**safe**"}},
                        {"seq": 6, "cursor": "c0:6", "run_id": "main-run-1", "kind": "run_finished", "payload": {"run_state": "ok", "generation": "gen-b"}}
                    ]
                },
                {
                    "id": "worker", "purpose": "worker build", "state": "running",
                    "read_only": false, "unread": 0,
                    "events": [
                        {"seq": 1, "cursor": "c0:1", "run_id": "worker-run-1", "kind": "run_started", "payload": {"run_id": "worker-run-1", "text": "build()", "state": "running", "cell_index": 1}}
                    ]
                }
            ]
        });
        let lines = terminal_view_lines(&snapshot).join("\n");
        for needle in [
            "TERMINALS",
            "[main] primary python · idle · 2 unread",
            "REPL-Tools: automata.terminal.run, automata.fs.edit",
            "REPLAY & JOURNAL",
            "main-run-1 · main · ok · generation gen-a, snapshot-rev-4, gen-b (changed generation components)",
            "live re-execution can diverge",
            "diff note.py",
            "+new",
            "table · \"a\" │ \"b\"",
            "**safe**",
        ] {
            assert!(lines.contains(needle), "missing {needle} in:\n{lines}");
        }
        let observer = json!({
            "revision": 4,
            "read_only": true,
            "observer": true,
            "terminals": [{
                "id": "main", "purpose": "primary python", "state": "idle",
                "read_only": true, "unread": 0,
                "events": snapshot["terminals"][0]["events"].clone()
            }]
        });
        let observer_lines = terminal_view_lines(&observer).join("\n");
        assert!(
            observer_lines.contains("OBSERVER · READ-ONLY"),
            "{observer_lines}"
        );
        assert!(observer_lines.contains("fork disabled"), "{observer_lines}");
        assert!(
            !observer_lines.contains("fork branches session"),
            "{observer_lines}"
        );
        let mut many = Vec::new();
        for index in 0..600u64 {
            many.push(json!({
                "seq": index + 1,
                "cursor": format!("c0:{}", index + 1),
                "run_id": format!("run-{}", index / 3),
                "kind": if index % 3 == 0 { "run_started" } else { "output_delta" },
                "payload": {"run_id": format!("run-{}", index / 3), "text": "x", "state": "ok"}
            }));
        }
        let bounded = json!({
            "revision": 1,
            "terminals": [{"id": "main", "purpose": "bounded", "state": "idle", "events": many}]
        });
        let bounded_lines = terminal_view_lines(&bounded).join("\n");
        assert!(
            bounded_lines.contains("earlier event(s) omitted"),
            "{bounded_lines}"
        );
        assert!(!bounded_lines.contains('\u{1b}'));
    }

    #[test]
    fn show_media_image_decodes_and_parses_with_shared_validator() {
        let png = gui_base64_decode(
            "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=",
        );
        let decoded = image::load_from_memory(&png).expect("tiny PNG decodes");
        assert_eq!(decoded.width(), 1);
        assert_eq!(decoded.height(), 1);
        let image_show = automata_ui::show_media::parse_image(&serde_json::json!({
            "attachment": "att-1", "alt": "Tiny", "width": 1, "height": 1,
            "mime": "image/png"
        }))
        .expect("image show parses");
        assert_eq!(image_show.alt, "Tiny");
        let video_show = automata_ui::show_media::parse_video(&serde_json::json!({
            "path": "media/demo.mp4", "duration_ms": 1200,
            "poster": {"path": "media/poster.png"}
        }))
        .expect("video show parses");
        assert_eq!(video_show.mime, "video/mp4");
        assert!(
            automata_ui::show_media::parse_image(&serde_json::json!({
                "path": "../escape.png"
            }))
            .is_err()
        );
    }

    #[test]
    fn cell_keys_summaries_and_snapshot_states_cover_cells_and_runs() {
        let ok_cell = json!({
            "type": "cell", "id": "cell-1", "n": 1, "state": "ok",
            "code": "print(1)", "stdout": "1\n2\n", "result": "2",
            "annotations": ["a"]
        });
        assert_eq!(gui_cell_key(&ok_cell), "id:cell-1");
        assert!(!gui_cell_default_open(&ok_cell));
        let summary = gui_cell_summary(&ok_cell);
        assert!(summary.contains("2 stdout lines"), "{summary}");
        assert!(summary.contains("result"), "{summary}");
        assert!(summary.contains("1 annotation"), "{summary}");
        let failed = json!({"type": "cell", "n": 4, "state": "error", "traceback": "boom"});
        assert_eq!(gui_cell_key(&failed), "cell:4");
        assert!(gui_cell_default_open(&failed));
        let snapshot = json!({
            "transcript": [ok_cell, failed],
            "terminals": [{
                "id": "main",
                "events": [
                    {"kind": "run_started", "payload": {"run_id": "run-ok", "state": "running"}},
                    {"kind": "run_finished", "payload": {"run_id": "run-ok", "run_state": "ok"}},
                    {"kind": "run_started", "payload": {"run_id": "run-bad", "state": "running"}},
                    {"kind": "run_finished", "payload": {"run_id": "run-bad", "run_state": "error"}}
                ]
            }]
        });
        let states = gui_snapshot_cell_states(&snapshot);
        assert!(states.contains(&(String::from("id:cell-1"), false)));
        assert!(states.contains(&(String::from("cell:4"), true)));
        assert!(states.contains(&(String::from("run:main:run-ok"), false)));
        assert!(states.contains(&(String::from("run:main:run-bad"), true)));
    }

    #[test]
    fn cell_toggles_reset_on_session_switch() {
        let snapshot = json!({
            "session": {"id": "s1"},
            "transcript": [
                {"type": "cell", "id": "cell-1", "n": 1, "state": "ok", "code": "a = 1"},
                {"type": "cell", "id": "cell-2", "n": 2, "state": "error", "code": "boom()", "traceback": "bad"}
            ]
        });
        let mut app = AutomataGui::from_snapshot(snapshot.clone());
        app.toggle_cell("id:cell-1", false);
        assert!(app.cell_is_expanded("id:cell-1", false));
        app.toggle_cell("id:cell-2", true);
        assert!(!app.cell_is_expanded("id:cell-2", true));
        app.toggle_all_cells(&snapshot);
        assert!(app.cell_is_expanded("id:cell-1", false));
        assert!(app.cell_is_expanded("id:cell-2", true));
        app.toggle_all_cells(&snapshot);
        assert!(!app.cell_is_expanded("id:cell-1", false));
        assert!(!app.cell_is_expanded("id:cell-2", true));
        app.toggle_cell("id:cell-1", false);
        assert!(app.cell_is_expanded("id:cell-1", false));
        app.snapshot = Some(json!({"session": {"id": "s2"}, "transcript": []}));
        app.sync_cell_session();
        assert!(app.expanded_cells.is_empty());
        assert!(app.collapsed_cells.is_empty());
    }
}

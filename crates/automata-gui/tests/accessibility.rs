use automata_gui::AutomataGui;
use egui_kittest::{Harness, kittest::Queryable};
use serde_json::json;

#[test]
fn accessible_tree_exposes_controls_and_keyboard_overlays_traverse()
-> Result<(), Box<dyn std::error::Error>> {
    let snapshot = automata_web::test_state(0).snapshot();
    let app = AutomataGui::from_snapshot(snapshot)?;
    let mut harness = Harness::builder()
        .with_size(egui::vec2(1280.0, 800.0))
        .build_ui_state(|ui, app| app.ui_contents(ui), app);
    harness.run_steps(3);

    // Accessible names for the main controls in the pure-Rust GUI.
    for label in ["Sessions", "Commands Ctrl K", "?", "Inspector", "Send"] {
        assert!(
            harness.get_all_by_label_contains(label).count() >= 1,
            "missing accessible control label {label}"
        );
    }
    assert!(harness.get_all_by_label_contains("Context window").count() > 0);

    // Keyboard-only overlay traversal.
    harness.key_press(egui::Key::F1);
    harness.run_steps(3);
    assert!(
        harness
            .get_all_by_label_contains("Keyboard shortcuts")
            .count()
            > 0,
        "F1 opens help"
    );
    harness.key_press(egui::Key::Escape);
    harness.run_steps(3);
    assert!(
        harness
            .query_by_label_contains("Keyboard shortcuts")
            .is_none(),
        "Escape closes help"
    );

    harness.get_by_label("Commands Ctrl K").click();
    harness.run();
    assert!(
        harness
            .get_all_by_label_contains("Create a fresh session")
            .count()
            > 0,
        "palette opens with commands"
    );
    harness.key_press(egui::Key::Escape);
    harness.run_steps(3);
    assert!(
        harness
            .query_by_label_contains("Create a fresh session")
            .is_none(),
        "Escape closes palette"
    );
    Ok(())
}

#[test]
fn daily_driver_controls_and_overlays_are_accessible() -> Result<(), Box<dyn std::error::Error>> {
    use serde_json::Value;

    let web = automata_web::WebState::new(0);
    let mut snapshot = web
        .apply_sync(&json!({"type": "reset", "scenario": "showcase"}))
        .map_err(|error| format!("{error:?}"))?;
    snapshot["paused"] = json!(true);
    snapshot["queue"] = json!([
        {"id": "q-1", "text": "Queued prompt", "mode": "next_round", "attachments": []}
    ]);
    snapshot["queue_paused"] = Value::Null;
    snapshot["goal"] = json!({
        "objective": "Ship SW-04",
        "status": "active",
        "tokens_used": 10,
        "token_budget": 100,
        "turns_used": 1,
        "turn_budget": 8
    });
    snapshot["graph"] = json!({
        "nodes": [
            {"id": "n1", "kind": "symbol", "label": "feed", "path": "src/parser.py", "line": 12, "detail": "function feed"}
        ],
        "edges": [{"from": "n1", "to": "n2", "kind": "calls"}]
    });
    snapshot["hidden_transcript"] = json!([
        {"type": "user", "id": "hidden-1", "text": "Hidden message"}
    ]);
    snapshot["instructions"] = json!([
        {"name": "role", "kind": "role", "source": "prompts/implementer.md", "tokens": 100}
    ]);
    snapshot["symbols"] = json!([
        {"name": "feed", "kind": "function", "source": "src/parser.py", "line": 12}
    ]);
    snapshot["subagents"] = json!([
        {"task": "Inspect parser", "status": "running", "tokens": 50}
    ]);
    let app = AutomataGui::from_snapshot(snapshot)?;
    let mut harness = Harness::builder()
        .with_size(egui::vec2(1280.0, 800.0))
        .build_ui_state(|ui, app| app.ui_contents(ui), app);
    harness.run_steps(3);
    for label in [
        "Search transcript",
        "Pause",
        "Attachment path",
        "Attach",
        "Attachments",
        "Goal",
        "Graph",
        "Delete session",
        "Undo rewind",
        "Resume harness",
        "Take next",
        "Clear queue",
        "Queued prompt",
        "INSTRUCTIONS",
        "SYMBOLS",
        "SUBAGENTS",
    ] {
        assert!(
            harness.get_all_by_label_contains(label).count() >= 1,
            "missing daily-driver label {label}"
        );
    }
    harness.get_by_label("Goal").click();
    harness.run_steps(2);
    assert!(harness.get_all_by_label_contains("Ship SW-04").count() >= 1);
    assert!(harness.get_all_by_label_contains("Objective").count() >= 1);
    harness.get_by_label("Set goal").click();
    harness.run_steps(2);
    assert!(
        harness
            .get_all_by_label_contains("a goal objective is required")
            .count()
            >= 1,
        "empty goal objective is rejected visibly"
    );
    harness.get_by_label("Graph").click();
    harness.run_steps(2);
    assert!(harness.get_all_by_label_contains("GRAPH INSPECTOR").count() >= 1);
    assert!(harness.get_all_by_label_contains("1 / 1 nodes").count() >= 1);
    assert!(harness.get_all_by_label_contains("feed").count() >= 1);
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::K);
    harness.run_steps(2);
    assert!(
        harness
            .get_all_by_label_contains("Create a fresh session")
            .count()
            >= 1,
        "Ctrl+K opens palette on the daily-driver layout"
    );
    harness.key_press(egui::Key::Escape);
    harness.run_steps(2);
    assert!(
        harness
            .query_by_label_contains("Create a fresh session")
            .is_none(),
        "Escape closes the palette"
    );
    Ok(())
}

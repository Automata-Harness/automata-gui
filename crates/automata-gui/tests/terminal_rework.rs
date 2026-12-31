// SPDX-License-Identifier: MIT OR Apache-2.0
#![recursion_limit = "256"]

use automata_gui::AutomataGui;
use egui_kittest::{Harness, kittest::Queryable};
use serde_json::{Value, json};

fn terminal_snapshot() -> Value {
    json!({
        "epoch": 1,
        "revision": 2,
        "status": "complete",
        "style": "loom",
        "theme": "ayu-dark",
        "session": {
            "id": "sess_terminal",
            "title": "Terminal workspace",
            "branch": "main",
            "status": "complete"
        },
        "sessions": [
            {"id": "sess_terminal", "title": "Terminal workspace", "status": "complete", "cells": 2, "active": true}
        ],
        "open_sessions": [
            {"id": "sess_terminal", "title": "Terminal workspace", "status": "complete", "cells": 2, "active": true}
        ],
        "workspace": {"name": "workspace", "path": "/tmp/opencode/workspace"},
        "transcript": [
            {"type": "user", "id": "u-1", "text": "Inspect the terminal transcript."}
        ],
        "context": {"used": 10, "window": 1000, "percent": 1, "rounds": []},
        "repl": {"count": 0, "annotations": [], "cells": []},
        "instructions": [],
        "symbols": [],
        "subagents": [],
        "models": [],
        "agents": [],
        "provider": {"name": "refuseless", "auth": "present", "status": "ready"},
        "plugins": [],
        "effort": {"level": "medium", "model": "m", "offered": ["low", "medium"]},
        "terminals": [
            {
                "id": "main",
                "purpose": "primary python",
                "state": "idle",
                "read_only": false,
                "unread": 2,
                "events": [
                    {"seq": 1, "cursor": "c0:1", "run_id": "main-run-1", "kind": "run_started", "payload": {"run_id": "main-run-1", "text": "print('main ready')", "state": "ok", "cell_index": 0, "generation": "gen-a"}},
                    {"seq": 2, "cursor": "c0:2", "run_id": "main-run-1", "kind": "output_delta", "payload": {"text": "main ready\n42", "generation": "gen-a"}},
                    {"seq": 3, "cursor": "c0:3", "run_id": "main-run-1", "kind": "semantic_cell", "payload": {"cell": "diff", "path": "note.py", "summary": "Edited note.py", "diff": "-old\n+new"}},
                    {"seq": 4, "cursor": "c0:4", "run_id": "main-run-1", "kind": "semantic_cell", "payload": {"cell": "table", "columns": ["file", "result"], "rows": [["note.py", "ok"]]}},
                    {"seq": 5, "cursor": "c0:5", "run_id": "main-run-1", "kind": "semantic_cell", "payload": {"cell": "markdown", "text": "**Edited** note.py safely"}},
                    {"seq": 6, "cursor": "c0:6", "run_id": "main-run-1", "kind": "run_finished", "payload": {"run_state": "ok", "generation": "gen-b"}},
                    {"seq": 7, "cursor": "c0:7", "run_id": null, "kind": "mystery_event", "payload": {"text": "unknown event fallback"}}
                ]
            },
            {
                "id": "worker",
                "purpose": "worker build",
                "state": "running",
                "read_only": false,
                "unread": 0,
                "events": [
                    {"seq": 1, "cursor": "c0:1", "run_id": "worker-run-1", "kind": "run_started", "payload": {"run_id": "worker-run-1", "text": "print('live line')", "state": "running", "cell_index": 1}},
                    {"seq": 2, "cursor": "c0:2", "run_id": "worker-run-1", "kind": "output_delta", "payload": {"text": "live line\n"}}
                ]
            }
        ]
    })
}
fn make_harness(
    app: AutomataGui,
    width: f32,
    height: f32,
    ppp: f32,
) -> Harness<'static, AutomataGui> {
    Harness::builder()
        .with_size(egui::vec2(width, height))
        .with_pixels_per_point(ppp)
        .build_ui_state(|ui, app| app.ui_contents(ui), app)
}

#[test]
fn gui_terminal_rework_tabs_replay_theme_motion_and_sizes() -> Result<(), Box<dyn std::error::Error>>
{
    let mut snapshot = terminal_snapshot();
    snapshot["theme"] = json!("ayu-dark");
    let app = AutomataGui::from_snapshot(snapshot)?;
    let mut harness = make_harness(app, 1280.0, 1600.0, 1.0);
    harness.run_steps(3);
    harness.get_by_label("Terminals  2").click();
    harness.run_steps(3);
    for label in [
        "Terminals",
        "Replay & journal",
        "Fork from here",
        "Theme: Ayu Dark",
        "Reduce motion",
    ] {
        assert!(
            harness.get_all_by_label_contains(label).count() >= 1,
            "missing terminal rework label {label}"
        );
    }
    assert!(
        harness
            .get_all_by_label_contains("main | idle | 2 unread")
            .count()
            >= 1,
        "main terminal tab with unread marker"
    );
    assert!(
        harness
            .get_all_by_label_contains("worker | running")
            .count()
            >= 1,
        "worker terminal tab"
    );
    assert!(
        harness.query_by_label_contains("diff note.py").is_none(),
        "ok terminal run starts collapsed"
    );
    harness.get_by_label_contains("run main-run-1").click();
    harness.run_steps(3);
    assert!(
        harness.get_all_by_label_contains("diff note.py").count() >= 1,
        "expanded terminal run shows semantic cells"
    );
    harness
        .get_all_by_label_contains("worker | running")
        .next()
        .ok_or("worker terminal tab")?
        .click();
    harness.run_steps(5);
    assert!(
        harness.query_by_label_contains("primary python").is_none(),
        "selected terminal pane filters main transcript: {:?}",
        harness
            .get_all_by_label_contains("primary python")
            .map(|node| format!("{node:?}"))
            .collect::<Vec<_>>()
    );
    assert!(
        harness.get_all_by_label_contains("worker build").count() >= 1,
        "worker transcript remains"
    );
    harness
        .get_all_by_label_contains("main | idle | 2 unread")
        .next()
        .ok_or("main terminal tab")?
        .click();
    harness.run_steps(3);
    assert!(
        harness.get_all_by_label_contains("primary python").count() >= 1,
        "selecting main restores transcript"
    );
    harness.get_by_label("Review main-run-1").click();
    harness.run();
    assert!(
        harness.get_all_by_label_contains("output_delta").count() >= 1,
        "review expands journal events"
    );
    assert!(
        harness.query_by_label("Hide review main-run-1").is_some(),
        "review toggle label changes"
    );
    harness.get_by_label("Hide review main-run-1").click();
    harness.run();
    harness.get_by_label("Theme: Ayu Dark").click();
    harness.run();
    assert!(
        harness
            .get_all_by_label_contains("Theme: Ayu Light")
            .count()
            >= 1,
        "theme switch cycles to Ayu Light"
    );
    harness.get_by_label("Reduce motion").click();
    harness.run();
    Ok(())
}

#[test]
fn gui_terminal_rework_keeps_controls_at_small_sizes() -> Result<(), Box<dyn std::error::Error>> {
    for (width, height, ppp) in [
        (1024.0, 700.0, 1.0),
        (800.0, 600.0, 1.0),
        (1280.0, 800.0, 1.5),
    ] {
        let mut small = make_harness(
            AutomataGui::from_snapshot(terminal_snapshot())?,
            width,
            height,
            ppp,
        );
        small.run_steps(2);
        for label in ["Sessions", "Commands Ctrl K", "Inspector", "Send"] {
            assert!(
                small.get_all_by_label_contains(label).count() >= 1,
                "missing {label} at {width}x{height} dpi {ppp}"
            );
        }
    }
    Ok(())
}

#[test]
fn gui_observer_has_no_mutation_controls_and_error_reconnect_is_visible()
-> Result<(), Box<dyn std::error::Error>> {
    let mut snapshot = terminal_snapshot();
    snapshot["read_only"] = json!(true);
    snapshot["observer"] = json!(true);
    snapshot["error"] = json!("Connection lost: cached snapshot");
    let app = AutomataGui::from_snapshot(snapshot)?;
    let mut harness = make_harness(app, 1280.0, 800.0, 1.0);
    harness.run_steps(3);
    harness.get_by_label("Terminals  2").click();
    harness.run_steps(3);
    for label in [
        "Read-only observer",
        "Observer view · read-only transcript · input disabled",
        "Replay & journal",
        "Review",
        "Connection lost: cached snapshot",
        "Reconnect",
    ] {
        assert!(
            harness.get_all_by_label_contains(label).count() >= 1,
            "missing observer/error label {label}"
        );
    }
    for absent in [
        "Send",
        "New session",
        "Pause",
        "Stop",
        "Delete session",
        "Fork from here",
    ] {
        assert!(
            harness.query_by_label_contains(absent).is_none(),
            "observer mutation control present: {absent}: {:?}",
            harness
                .get_all_by_label_contains(absent)
                .map(|node| format!("{node:?}"))
                .collect::<Vec<_>>()
        );
    }
    assert!(
        harness
            .get_all_by_label_contains("main | idle | 2 unread")
            .count()
            >= 1,
        "observer terminal tabs remain visible"
    );
    Ok(())
}

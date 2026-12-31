// SPDX-License-Identifier: MIT OR Apache-2.0

use automata_gui::AutomataGui;
use egui_kittest::{Harness, kittest::Queryable};
use serde_json::json;

fn snapshot() -> serde_json::Value {
    json!({
        "epoch": 1,
        "revision": 1,
        "status": "complete",
        "style": "loom",
        "theme": "ayu-dark",
        "session": {"id": "s1", "title": "Cells", "branch": "main", "status": "complete"},
        "sessions": [{"id": "s1", "title": "Cells", "status": "complete", "cells": 2, "active": true}],
        "open_sessions": [{"id": "s1", "title": "Cells", "status": "complete", "cells": 2, "active": true}],
        "workspace": {"name": "workspace", "path": "/tmp/opencode/workspace"},
        "transcript": [
            {"type": "user", "id": "u-1", "text": "Inspect the cells."},
            {"type": "show", "id": "show-ctx", "show_kind": "plain",
             "value": "visible context body", "fallback": "visible context body",
             "targets": ["context"], "context": {"label": "notes", "keep": true}},
            {"type": "cell", "id": "cell-0", "n": 0, "state": "ok", "duration": "0.1s",
             "code": "print(42)", "stdout": "42\n", "result": "42", "annotations": []},
            {"type": "cell", "id": "cell-1", "n": 1, "state": "error", "duration": "0.1s",
             "code": "boom()", "stdout": "", "result": "", "traceback": "Traceback: boom", "annotations": []}
        ],
        "context": {"used": 10, "window": 1000, "percent": 1, "rounds": []},
        "repl": {"count": 2, "annotations": [], "cells": []},
        "instructions": [],
        "symbols": [],
        "subagents": [],
        "models": [],
        "agents": [],
        "provider": {"name": "refuseless", "auth": "present", "status": "ready"},
        "plugins": [],
        "effort": {"level": "medium", "model": "m", "offered": ["low", "medium"]}
    })
}

#[test]
fn gui_cells_collapse_and_show_context_renders_without_clicking()
-> Result<(), Box<dyn std::error::Error>> {
    let app = AutomataGui::from_snapshot(snapshot())?;
    let mut harness = Harness::builder()
        .with_size(egui::vec2(1280.0, 1200.0))
        .build_ui_state(|ui, app| app.ui_contents(ui), app);
    harness.run_steps(3);

    assert!(
        harness
            .get_all_by_label_contains("visible context body")
            .count()
            >= 1,
        "context show body rendered automatically"
    );
    assert!(
        harness
            .get_all_by_label_contains("REPL cell 0 | DONE")
            .count()
            >= 1,
        "ok cell header visible"
    );
    assert!(
        harness.query_by_label_contains("print(42)").is_none(),
        "ok cell body starts collapsed"
    );
    assert!(
        harness.get_all_by_label_contains("boom()").count() >= 1,
        "error cell opens automatically"
    );
    assert!(
        harness.get_all_by_label_contains("Traceback: boom").count() >= 1,
        "error traceback visible"
    );
    harness.get_by_label_contains("REPL cell 0 | DONE").click();
    harness.run_steps(3);
    assert!(
        harness.get_all_by_label_contains("print(42)").count() >= 1,
        "cell expands on click"
    );
    harness.get_by_label("Collapse all cells").click();
    harness.run_steps(3);
    assert!(
        harness.query_by_label_contains("print(42)").is_none(),
        "collapse all folds cells"
    );
    assert!(
        harness.query_by_label_contains("boom()").is_none(),
        "collapse all folds failed cells too"
    );
    harness.get_by_label("Expand all cells").click();
    harness.run_steps(3);
    assert!(
        harness.get_all_by_label_contains("boom()").count() >= 1,
        "expand all reopens cells"
    );
    Ok(())
}

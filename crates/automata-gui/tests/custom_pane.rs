// SPDX-License-Identifier: MIT OR Apache-2.0
use automata_gui::AutomataGui;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use serde_json::json;

fn snapshot_with_pane(pane: serde_json::Value) -> serde_json::Value {
    let mut snapshot = automata_web::test_state(0).snapshot();
    snapshot["plugin_pane"] = pane;
    snapshot
}

fn open_plugins(app: AutomataGui) -> Harness<'static, AutomataGui> {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(1280.0, 800.0))
        .build_ui_state(|ui, app| app.ui_contents(ui), app);
    harness.run_steps(2);
    harness.get_by_label("Plugins").click();
    harness.run_steps(2);
    harness
}

#[test]
fn custom_pane_canvas_and_scene_render_in_gui_plugins_tab() {
    let snapshot = snapshot_with_pane(json!({
        "custom_pane": {
            "schema_version": 1,
            "id": "sample.chart",
            "title": "Activity chart",
            "targets": ["tui", "web", "gui"],
            "actions": ["focus", "toggle"],
            "update_rate_hz": 5,
            "max_width": 24,
            "max_height": 10,
            "fallback": "Chart fallback",
            "render": {"kind": "canvas", "width": 8, "height": 2, "rows": ["  ▃  ▅  ", "▁██▁██▁ "]}
        }
    }));
    let harness = open_plugins(AutomataGui::from_snapshot(snapshot).expect("offline backend"));
    assert!(harness.get_all_by_label_contains("Activity chart").count() >= 1);
    assert!(harness.get_all_by_label_contains("▁██▁██▁").count() >= 1);
    assert!(harness.get_all_by_label_contains("focus").count() >= 1);

    let snapshot = snapshot_with_pane(json!({
        "custom_pane": {
            "schema_version": 1,
            "id": "sample.scene",
            "title": "Scene pane",
            "targets": ["gui"],
            "fallback": "Scene fallback",
            "max_width": 16,
            "max_height": 6,
            "render": {"kind": "scene", "primitives": [
                {"kind": "rect", "x": 0, "y": 0, "width": 6, "height": 3},
                {"kind": "text", "x": 1, "y": 1, "text": "75% chart"}
            ]}
        }
    }));
    let harness = open_plugins(AutomataGui::from_snapshot(snapshot).expect("offline backend"));
    assert!(harness.get_all_by_label_contains("Scene pane").count() >= 1);
    assert!(harness.get_all_by_label_contains("75% chart").count() >= 1);
}

#[test]
fn custom_pane_invalid_or_unsupported_html_falls_back_without_script_content() {
    let unsupported = snapshot_with_pane(json!({
        "custom_pane": {
            "schema_version": 1,
            "id": "sample.html",
            "title": "Static diagram",
            "targets": ["web"],
            "fallback": "Diagram fallback",
            "render": {"kind": "html", "html": "<div>safe web only</div>"}
        }
    }));
    let harness = open_plugins(AutomataGui::from_snapshot(unsupported).expect("offline backend"));
    assert!(
        harness
            .get_all_by_label_contains("Diagram fallback")
            .count()
            >= 1
    );

    let hostile = snapshot_with_pane(json!({
        "custom_pane": {
            "schema_version": 1,
            "id": "sample.bad",
            "title": "Hostile pane",
            "targets": ["gui", "web"],
            "max_width": 16,
            "max_height": 6,
            "fallback": "wanted fallback",
            "render": {"kind": "html", "html": "<script>alert(1)</script>"}
        }
    }));
    let harness = open_plugins(AutomataGui::from_snapshot(hostile).expect("offline backend"));
    assert!(
        harness
            .get_all_by_label_contains("Custom pane unavailable: pane.forbidden_html")
            .count()
            >= 1
    );
    assert!(harness.query_by_label_contains("alert(1)").is_none());

    let oversized = snapshot_with_pane(json!({
        "custom_pane": {
            "schema_version": 1,
            "id": "sample.big",
            "title": "Big pane",
            "targets": ["web"],
            "fallback": "fallback",
            "render": {"kind": "canvas", "width": 64, "height": 24, "rows": ["x".repeat(65)]}
        }
    }));
    let harness = open_plugins(AutomataGui::from_snapshot(oversized).expect("offline backend"));
    assert!(
        harness
            .get_all_by_label_contains("Custom pane unavailable: pane.oversized")
            .count()
            >= 1
    );
}

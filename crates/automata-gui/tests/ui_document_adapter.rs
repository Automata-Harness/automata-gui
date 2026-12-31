// SPDX-License-Identifier: MIT OR Apache-2.0
use automata_gui::{AutomataGui, resolve_snapshot_ui_document};
use automata_ui::document::UiSurface;
use egui_kittest::{Harness, kittest::Queryable};
use serde_json::json;

#[test]
fn shared_document_region_maps_tabs_hover_and_fallback_in_egui()
-> Result<(), Box<dyn std::error::Error>> {
    let snapshot = automata_web::test_state(0).snapshot();
    let resolved = resolve_snapshot_ui_document(&snapshot)?;
    assert_eq!(resolved.surface, UiSurface::Gui);
    assert_eq!(resolved.fallback_count(), 1);
    let app = AutomataGui::from_snapshot(snapshot)?;
    let mut harness = Harness::builder()
        .with_size(egui::vec2(1280.0, 800.0))
        .build_ui_state(|ui, app| app.ui_contents(ui), app);
    harness.run_steps(3);
    harness.get_by_label_contains("Workspace panels").click();
    harness.run_steps(3);
    for label in [
        "Shared UI document",
        "Session tabs",
        "Fix streamed parser",
        "New session",
        "Review parser patch",
        "Session details",
        "Fix streamed parser - complete",
        "Embedded scene unavailable",
    ] {
        assert!(
            harness.get_all_by_label_contains(label).count() >= 1,
            "missing accessible label {label}"
        );
    }
    let _ = harness.get_by_label("Embedded scene unavailable");
    Ok(())
}

#[test]
fn hostile_document_fails_closed_and_host_permission_remains_rendered()
-> Result<(), Box<dyn std::error::Error>> {
    let web = automata_web::WebState::new(0);
    let mut snapshot = web
        .apply_sync(&json!({"type": "reset", "scenario": "permission"}))
        .map_err(|error| format!("{error:?}"))?;
    snapshot["ui_document"] = json!({
        "schema_version": 1,
        "root": {
            "id": "permission.approval",
            "kind": "modal",
            "text": "Approve permission"
        }
    });
    let error = resolve_snapshot_ui_document(&snapshot)
        .err()
        .ok_or("protected region refused")?;
    assert_eq!(error.code(), "document.protected_region");
    snapshot["ui_document"] = json!({
        "schema_version": 1,
        "root": {"id": "ordinary.button", "kind": "button", "action": "trust_decision"}
    });
    let error = resolve_snapshot_ui_document(&snapshot)
        .err()
        .ok_or("protected action refused")?;
    assert_eq!(error.code(), "document.protected_region");
    let app = AutomataGui::from_snapshot(snapshot)?;
    let mut harness = Harness::builder()
        .with_size(egui::vec2(1280.0, 800.0))
        .build_ui_state(|ui, app| app.ui_contents(ui), app);
    harness.run_steps(3);
    harness.get_by_label_contains("Workspace panels").click();
    harness.run_steps(3);
    assert!(
        harness
            .get_all_by_label_contains("Shared UI document error")
            .count()
            >= 1,
        "hostile document error banner visible"
    );
    assert!(
        harness
            .get_all_by_label_contains("document.protected_region")
            .count()
            >= 1,
        "protected region diagnostic visible"
    );
    assert!(
        harness.get_all_by_label_contains("Approve once").count() >= 1,
        "host permission control remains host-rendered"
    );
    assert!(
        harness.get_all_by_label_contains("Deny").count() >= 1,
        "host deny control remains host-rendered"
    );
    assert!(
        harness
            .get_all_by_label_contains("Apply the parser patch")
            .count()
            >= 1,
        "host permission question remains visible"
    );
    Ok(())
}

#[test]
fn document_override_snapshot_changes_egui_region_output() -> Result<(), Box<dyn std::error::Error>>
{
    let web = automata_web::WebState::new(0);
    let snapshot = web
        .apply_sync(&json!({"type": "reset", "scenario": "document_override"}))
        .map_err(|error| format!("{error:?}"))?;
    let resolved = resolve_snapshot_ui_document(&snapshot)?;
    assert_eq!(resolved.fallback_count(), 1);
    let app = AutomataGui::from_snapshot(snapshot.clone())?;
    let mut harness = Harness::builder()
        .with_size(egui::vec2(1280.0, 800.0))
        .build_ui_state(|ui, app| app.ui_contents(ui), app);
    harness.run_steps(3);
    harness.get_by_label_contains("Workspace panels").click();
    harness.run_steps(3);
    for label in [
        "Document override active",
        "New override session",
        "Scene override fallback",
    ] {
        assert!(
            harness.query_by_label(label).is_some()
                || harness.get_all_by_label_contains(label).count() >= 1,
            "missing override label {label}"
        );
    }
    assert!(harness.query_by_label("Scene override fallback").is_some());

    let mut invalid = snapshot;
    invalid["ui_document"] = json!({
        "schema_version": 1,
        "root": {"id": "root", "kind": "script"}
    });
    let error = resolve_snapshot_ui_document(&invalid)
        .err()
        .ok_or("unknown node refused")?;
    assert_eq!(error.code(), "document.invalid_intrinsic");
    Ok(())
}

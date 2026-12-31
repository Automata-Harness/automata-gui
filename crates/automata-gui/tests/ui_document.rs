// SPDX-License-Identifier: MIT OR Apache-2.0
use automata_gui::{resolve_ui_document, ui_document_capabilities};
use automata_ui::document::{ResolvedNode, UiSurface, fixtures};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use serde_json::{Value, json};

fn walk_node(node: &ResolvedNode, ids: &mut Vec<String>) {
    ids.push(node.id().to_owned());
    match node {
        ResolvedNode::Rendered { children, .. } => {
            for child in children {
                walk_node(child, ids);
            }
        }
        ResolvedNode::Fallback { .. } => {}
    }
}

fn snapshot() -> Value {
    json!({
        "workspace": {"name": "automata", "path": "/workspace/automata"},
        "sessions": [
            {"id": "a", "title": "First", "active": false},
            {"id": "b", "title": "Review", "active": true}
        ],
        "open_sessions": [
            {"id": "a", "title": "First", "status": "complete", "active": false},
            {"id": "b", "title": "Review parser patch", "status": "permission", "active": true}
        ]
    })
}

#[test]
fn shared_ui_document_capabilities_and_fallback_for_gui() {
    let caps = ui_document_capabilities();
    assert_eq!(caps.surface, UiSurface::Gui);
    assert_eq!(caps.schema_versions, vec![1]);
    assert!(caps.supported.iter().any(|kind| kind == "tab-strip"));
    assert!(caps.unsupported.iter().any(|kind| kind == "scene-ref"));
    assert!(caps.fallback);

    let resolved = resolve_ui_document(fixtures::CROSS_SURFACE, &snapshot()).expect("resolve");
    assert_eq!(resolved.schema_version, 1);
    assert_eq!(resolved.surface, caps.surface);
    assert_eq!(resolved.fallback_count(), 1);
    assert!(resolved.has_fallback());
    assert_eq!(resolved.diagnostics[0].path, "root.children[3]");
    assert_eq!(resolved.diagnostics[0].id, "surface.scene");
    assert_eq!(resolved.diagnostics[0].text, "Embedded scene unavailable");
    match resolved.root {
        ResolvedNode::Rendered { children, .. } => {
            assert_eq!(children[0].id(), "surface.heading");
            assert!(children[3].is_fallback());
            assert_eq!(children[3].id(), "surface.scene");
        }
        ResolvedNode::Fallback { text, .. } => panic!("unexpected root fallback: {text}"),
    }

    let tabs = resolve_ui_document(fixtures::SESSION_TABS, &snapshot()).expect("tabs");
    assert!(!tabs.has_fallback());
    assert_eq!(tabs.root.id(), "workspace.tabs");
    assert_eq!(tabs.root.kind(), automata_ui::document::Intrinsic::TabStrip);

    let error = resolve_ui_document(fixtures::INVALID_UNKNOWN_FIELD, &snapshot())
        .expect_err("negative fixture");
    assert_eq!(error.code(), "document.unknown_field");
}

#[test]
fn shared_region_document_covers_every_region_and_overlay_changes_gui_resolution() {
    use automata_ui::regions::{DISPLAYED_REGIONS, merge_overlay, overlay_from_nodes};

    let resolved = resolve_ui_document(fixtures::REGIONS, &snapshot()).expect("regions resolve");
    assert_eq!(resolved.fallback_count(), 0);
    let mut ids = Vec::new();
    walk_node(&resolved.root, &mut ids);
    for spec in DISPLAYED_REGIONS {
        assert!(
            ids.iter().any(|id| id == spec.id),
            "missing region {}",
            spec.id
        );
    }

    let mut nodes = Vec::new();
    for (index, spec) in DISPLAYED_REGIONS.iter().enumerate() {
        nodes.push(json!({
            "id": spec.id,
            "kind": "text",
            "title": format!("Override {}", spec.id),
            "text": format!("GUIREGION{index}")
        }));
    }
    nodes.push(json!({
        "id": "plugin.gui_extra",
        "kind": "text",
        "text": "GUIAPPENDED"
    }));
    let overlay = overlay_from_nodes(&Value::Array(nodes)).expect("overlay nodes");
    let merged = merge_overlay(&overlay).expect("merged region");
    let mut snapshot = snapshot();
    snapshot["ui_document"] = serde_json::to_value(&merged.document).expect("document");
    let rendered =
        automata_gui::resolve_snapshot_ui_document(&snapshot).expect("gui resolve merged");
    let mut rendered_ids = Vec::new();
    walk_node(&rendered.root, &mut rendered_ids);
    for (index, spec) in DISPLAYED_REGIONS.iter().enumerate() {
        assert!(rendered_ids.iter().any(|id| id == spec.id), "{}", spec.id);
        let marker = format!("GUIREGION{index}");
        let text = automata_ui::regions::resolved_text_map(&rendered);
        assert_eq!(text.get(spec.id).map(String::as_str), Some(marker.as_str()));
    }
    assert!(rendered_ids.iter().any(|id| id == "plugin.gui_extra"));
    let app = automata_gui::AutomataGui::from_snapshot(snapshot).expect("offline backend");
    let mut harness = Harness::builder()
        .with_size(egui::vec2(1280.0, 800.0))
        .build_ui_state(|ui, app| app.ui_contents(ui), app);
    harness.run_steps(3);
    harness.get_by_label_contains("Workspace panels").click();
    harness.run_steps(3);
    for index in 0..DISPLAYED_REGIONS.len() {
        let marker = format!("GUIREGION{index}");
        assert!(
            harness.get_all_by_label_contains(&marker).count() >= 1
                || harness.query_by_label(&marker).is_some(),
            "egui did not render region override {marker}"
        );
    }
    assert!(
        harness.get_all_by_label_contains("GUIAPPENDED").count() >= 1
            || harness.query_by_label("GUIAPPENDED").is_some(),
        "egui did not render appended region node"
    );
    let protected = overlay_from_nodes(&json!([
        {"id": "auth.prompt", "kind": "input", "text": "claimed"}
    ]));
    assert_eq!(
        protected.expect_err("protected region refused").code(),
        "document.protected_region"
    );
}

use automata_gui::AutomataGui;
use egui_kittest::{Harness, kittest::Queryable};

#[test]
fn accessible_tree_exposes_controls_and_keyboard_overlays_traverse() {
    let snapshot = automata_web::test_state(0).snapshot();
    let app = AutomataGui::from_snapshot(snapshot);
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
}

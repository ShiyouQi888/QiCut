//! Exercise workbench actions through the persistent project transaction.
use qicut_core::{QiCutEditCommand, QiCutProjectStore};
use qicut_project::{QiCutAsset, QiCutClip, QiCutProject};
use qicut_project_plugins::{
    QiCutProjectPluginPackage, qicut_declarative_workbench::qicut_apply_workbench_action,
    qicut_install_project_plugin, qicut_set_project_plugin_enabled,
};
use serde_json::json;

#[test]
fn qicut_workbench_is_undoable_and_idempotent() {
    let directory = tempfile::tempdir().unwrap();
    let mut project = QiCutProject::empty("test-project", "Test");
    let asset: QiCutAsset = serde_json::from_value(json!({
        "id": "image", "relative_path": "media/image.png", "kind": "image"
    }))
    .unwrap();
    let clip: QiCutClip = serde_json::from_value(json!({
        "id": "clip", "source": {"kind": "asset", "asset_id": "image"},
        "start_us": 0, "source_in_us": 0, "source_out_us": 1000000,
        "playback_rate": {"numerator": 1, "denominator": 1}
    }))
    .unwrap();
    project.assets.push(asset);
    project.sequences[0].tracks[0].clips.push(clip);
    let store =
        QiCutProjectStore::create(directory.path().join("QiCut.project.json"), project).unwrap();
    let manifest = json!({"title": {"en": "Looks"}, "native_workbench": {
        "version": 3, "actions": [{"id": "warm", "title": "Warm", "effects": [{"kind": "native", "effect": {"kind": "filter_sepia", "amount": 0.3}}],
        "animations": [{"property": "opacity", "keyframes": [
            {"at_us": 0, "value": {"kind": "scalar", "value": 0.0}, "easing": "linear"},
            {"at_us": 500000, "value": {"kind": "scalar", "value": 1.0}, "easing": "linear"}
        ]}]}]
    }}).to_string();
    qicut_install_project_plugin(
        directory.path(),
        QiCutProjectPluginPackage {
            plugin_id: "looks",
            manifest_json: &manifest,
            root_skill: None,
            nested_skills: &[],
            mcp_servers: &[],
            local_mcp_servers: &[],
            services: &[],
            trusted_local_servers: &[],
        },
    )
    .unwrap();
    qicut_apply_workbench_action(&store, "looks", "warm", "clip", "apply", 0).unwrap();
    qicut_apply_workbench_action(&store, "looks", "warm", "clip", "apply", 0).unwrap();
    let snapshot = store.snapshot().unwrap();
    assert_eq!(snapshot.revision, 1);
    assert_eq!(
        snapshot.sequences[0].tracks[0].clips[0]
            .visual
            .effects
            .len(),
        1
    );
    assert_eq!(snapshot.sequences[0].tracks[0].clips[0].animations.len(), 1);
    store.apply("undo", 1, QiCutEditCommand::Undo).unwrap();
    assert!(
        store.snapshot().unwrap().sequences[0].tracks[0].clips[0]
            .visual
            .effects
            .is_empty()
    );
    assert!(
        store.snapshot().unwrap().sequences[0].tracks[0].clips[0]
            .animations
            .is_empty()
    );
    qicut_set_project_plugin_enabled(directory.path(), "looks", false).unwrap();
    assert!(qicut_apply_workbench_action(&store, "looks", "warm", "clip", "disabled", 2).is_err());
}

//! Persistent timeline transaction regression tests.
use qicut_core::{QiCutEditCommand, QiCutProjectStore};
use qicut_project::{QiCutAsset, QiCutClip, QiCutProject};
use serde_json::json;

fn qicut_test_store() -> (tempfile::TempDir, QiCutProjectStore) {
    let directory = tempfile::tempdir().unwrap();
    let mut project = QiCutProject::empty("test-project", "Timeline test");
    let asset: QiCutAsset = serde_json::from_value(json!({
        "id": "image", "relative_path": "media/image.png", "kind": "image"
    }))
    .unwrap();
    let clip: QiCutClip = serde_json::from_value(json!({
        "id": "clip", "source": {"kind": "asset", "asset_id": "image"},
        "start_us": 0, "source_in_us": 0, "source_out_us": 2000000,
        "playback_rate": {"numerator": 1, "denominator": 1}
    }))
    .unwrap();
    project.assets.push(asset);
    project.sequences[0].tracks[0].clips.push(clip);
    let store =
        QiCutProjectStore::create(directory.path().join("QiCut.project.json"), project).unwrap();
    (directory, store)
}

#[test]
fn qicut_split_history_survives_reopen() {
    let (directory, store) = qicut_test_store();
    let command = QiCutEditCommand::SplitClip {
        clip_id: "clip".into(),
        split_at_us: 1_000_000,
        right_clip_id: "right".into(),
    };
    store.apply("split", 0, command.clone()).unwrap();
    store.apply("split", 0, command).unwrap();
    assert_eq!(store.snapshot().unwrap().revision, 1);
    drop(store);
    let reopened = QiCutProjectStore::open(directory.path().join("QiCut.project.json")).unwrap();
    let snapshot = reopened.snapshot().unwrap();
    let clips = &snapshot.sequences[0].tracks[0].clips;
    assert_eq!(clips.len(), 2);
    assert_eq!(clips[0].source_out_us, 1_000_000);
    assert_eq!(clips[1].start_us, 1_000_000);
    reopened.apply("undo", 1, QiCutEditCommand::Undo).unwrap();
    assert_eq!(
        reopened.snapshot().unwrap().sequences[0].tracks[0]
            .clips
            .len(),
        1
    );
    reopened.apply("redo", 2, QiCutEditCommand::Redo).unwrap();
    assert_eq!(
        reopened.snapshot().unwrap().sequences[0].tracks[0]
            .clips
            .len(),
        2
    );
}

#[test]
fn qicut_conflicts_and_locked_tracks_leave_project_unchanged() {
    let (directory, first) = qicut_test_store();
    let second = QiCutProjectStore::open(directory.path().join("QiCut.project.json")).unwrap();
    first
        .apply(
            "lock",
            0,
            QiCutEditCommand::SetTrackState {
                track_id: "track_video_1".into(),
                enabled: None,
                muted: None,
                locked: Some(true),
                collapsed: None,
            },
        )
        .unwrap();
    let move_command = QiCutEditCommand::MoveClip {
        clip_id: "clip".into(),
        start_us: 500_000,
        linkage: false,
    };
    assert_eq!(
        second
            .apply("stale", 0, move_command.clone())
            .unwrap_err()
            .code(),
        "REVISION_CONFLICT"
    );
    assert!(second.apply("locked", 1, move_command).is_err());
    let snapshot = second.snapshot().unwrap();
    assert_eq!(snapshot.revision, 1);
    assert_eq!(snapshot.sequences[0].tracks[0].clips[0].start_us, 0);
}

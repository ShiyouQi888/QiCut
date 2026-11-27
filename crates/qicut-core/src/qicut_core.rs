//! QiCut project store and transactional editing operations.

use std::{
    collections::{HashMap, HashSet, VecDeque},
    fs::{self, OpenOptions},
    io::{Read, Write},
    path::{Component, Path, PathBuf},
    sync::{Arc, Mutex},
    time::{SystemTime, UNIX_EPOCH},
};

use qicut_project::{
    QICUT_CANVAS_BOARD_LIMIT, QICUT_PRODUCT_MARKER, QICUT_REVIEW_REPLY_LIMIT, QICUT_SCHEMA_VERSION,
    QiCutAnimatedProperty, QiCutAnimationTrack, QiCutAsset, QiCutAssetKind, QiCutAssetProvenance,
    QiCutCanvasBoard, QiCutCanvasEdit, QiCutCanvasNodeKind, QiCutCaptionCue, QiCutClip,
    QiCutClipSource, QiCutClipVisual, QiCutColorAdjust, QiCutColorWheels, QiCutComposition,
    QiCutCrop, QiCutDiagnostic, QiCutEasing, QiCutEffect, QiCutKeyframe, QiCutLayer,
    QiCutLayerContent, QiCutLayerVisual, QiCutLut, QiCutLutSourceFormat, QiCutMask, QiCutMaskFade,
    QiCutMaskStroke, QiCutProject, QiCutRational, QiCutReviewAnnotation, QiCutReviewReply,
    QiCutSequence, QiCutTextAnimation, QiCutTrack, QiCutTrackKind, QiCutTransformAnchor,
    qicut_apply_canvas_edits, qicut_canvas_id_is_valid, qicut_convert_ctf_lut_to_cube,
    qicut_parse_cube_lut, qicut_snap_clip_start,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tempfile::NamedTempFile;
use thiserror::Error;

pub const QICUT_MANIFEST_NAME: &str = "QiCut.project.json";
pub const QICUT_DESKTOP_CONTEXT_FILE_NAME: &str = "QiCut-DesktopContext.json";
const QICUT_HISTORY_LIMIT: usize = 100;
const QICUT_RECEIPT_LIMIT: usize = 10_000;
const QICUT_HISTORY_FILE_NAME: &str = "QiCut-History.json";
const QICUT_TRANSACTION_FILE_NAME: &str = "QiCut-Transaction.json";
const QICUT_MIGRATION_REPORT_FILE_NAME: &str = "QiCut-Migration-Report.json";
const QICUT_PROJECT_LOCK_FILE_NAME: &str = "QiCut-Project.lock";
const QICUT_HISTORY_SCHEMA_VERSION: u32 = 1;
const QICUT_TRANSACTION_SCHEMA_VERSION: u32 = 1;
const QICUT_EDIT_CLIP_BATCH_LIMIT: usize = 999;

#[derive(Clone, Debug)]
pub struct QiCutMediaImportRequest {
    pub asset_id: String,
    pub kind: QiCutAssetKind,
    pub duration_us: Option<u64>,
    pub expected_revision: u64,
    pub operation_id: String,
    pub provenance: Option<QiCutAssetProvenance>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct QiCutClipMoveTarget {
    pub clip_id: String,
    pub start_us: u64,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct QiCutClipDuplicateTarget {
    pub clip_id: String,
    pub duplicate_clip_id: String,
    pub start_us: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "operation", rename_all = "snake_case")]
pub enum QiCutEditCommand {
    Undo,
    Redo,
    ReplaceProjectContent {
        assets: Vec<QiCutAsset>,
        sequences: Vec<qicut_project::QiCutSequence>,
        compositions: Vec<QiCutComposition>,
    },
    CreateSequence {
        sequence: QiCutSequence,
    },
    UpdateSequence {
        sequence_id: String,
        name: String,
        width: u32,
        height: u32,
        frame_rate: qicut_project::QiCutRational,
        audio_sample_rate: u32,
    },
    DeleteSequence {
        sequence_id: String,
    },
    RegisterAsset {
        asset: QiCutAsset,
    },
    RegisterLut {
        lut: QiCutLut,
    },
    RemoveLut {
        lut_id: String,
    },
    RelinkAsset {
        asset_id: String,
        relative_path: String,
        kind: QiCutAssetKind,
        duration_us: Option<u64>,
    },
    AddClips {
        sequence_id: String,
        track_id: String,
        clips: Vec<QiCutClip>,
    },
    AddClipsToTracks {
        sequence_id: String,
        batches: Vec<QiCutTrackClipBatch>,
    },
    AddClip {
        sequence_id: String,
        track_id: String,
        clip: QiCutClip,
    },
    DuplicateClip {
        clip_id: String,
        duplicate_clip_id: String,
        start_us: u64,
    },
    DuplicateClips {
        sequence_id: String,
        targets: Vec<QiCutClipDuplicateTarget>,
    },
    TrimClip {
        clip_id: String,
        source_in_us: u64,
        source_out_us: u64,
    },
    TrimClipStart {
        clip_id: String,
        source_in_us: u64,
    },
    SetClipPlaybackRate {
        clip_id: String,
        playback_rate: QiCutRational,
    },
    MoveClip {
        clip_id: String,
        start_us: u64,
    },
    MoveClips {
        sequence_id: String,
        targets: Vec<QiCutClipMoveTarget>,
    },
    DeleteClips {
        sequence_id: String,
        clip_ids: Vec<String>,
    },
    RippleDeleteClips {
        sequence_id: String,
        clip_ids: Vec<String>,
    },
    MoveClipSnapped {
        clip_id: String,
        start_us: u64,
        tolerance_us: u64,
    },
    SplitClip {
        clip_id: String,
        split_at_us: u64,
        right_clip_id: String,
    },
    DeleteClip {
        clip_id: String,
    },
    SetTrackState {
        track_id: String,
        enabled: Option<bool>,
        muted: Option<bool>,
        locked: Option<bool>,
    },
    CreateTrack {
        sequence_id: String,
        track_id: String,
        name: String,
        kind: QiCutTrackKind,
        index: Option<usize>,
    },
    CreateCaptionTrack {
        sequence_id: String,
        track: QiCutTrack,
        index: Option<usize>,
    },
    DeleteTrack {
        sequence_id: String,
        track_id: String,
    },
    SetCaptionCue {
        sequence_id: String,
        track_id: String,
        cue: QiCutCaptionCue,
    },
    DeleteCaptionCue {
        sequence_id: String,
        track_id: String,
        caption_id: String,
    },
    SetReviewAnnotation {
        annotation: QiCutReviewAnnotation,
    },
    DeleteReviewAnnotation {
        annotation_id: String,
    },
    SetReviewReply {
        annotation_id: String,
        reply: QiCutReviewReply,
    },
    DeleteReviewReply {
        annotation_id: String,
        reply_id: String,
    },
    ReplaceTrackCaptions {
        sequence_id: String,
        track_id: String,
        captions: Vec<QiCutCaptionCue>,
        #[serde(default)]
        caption_header: Option<String>,
        #[serde(default)]
        caption_language: Option<String>,
        #[serde(default)]
        caption_label: Option<String>,
        #[serde(default)]
        caption_notes: Vec<String>,
        #[serde(default)]
        caption_regions: Vec<String>,
        #[serde(default)]
        caption_styles: Vec<String>,
    },
    SetCaptionStyles {
        sequence_id: String,
        track_id: String,
        styles: Vec<String>,
    },
    CreateCanvasBoard {
        board: QiCutCanvasBoard,
    },
    DeleteCanvasBoard {
        board_id: String,
    },
    EditCanvasBoard {
        board_id: String,
        edits: Vec<QiCutCanvasEdit>,
    },
    AddCanvasCutToTimeline {
        board_id: String,
        cut_node_id: String,
        sequence_id: String,
        track_id: String,
        start_us: u64,
        still_duration_us: u64,
    },
    MoveTrack {
        sequence_id: String,
        track_id: String,
        destination_index: usize,
    },
    SetClipState {
        clip_id: String,
        enabled: Option<bool>,
        audio_gain: Option<f64>,
        #[serde(default)]
        audio_pan: Option<f64>,
    },
    SetClipAudioFades {
        clip_id: String,
        fade_in_us: Option<u64>,
        fade_out_us: Option<u64>,
    },
    SetClipVisualFades {
        clip_id: String,
        fade_in_us: Option<u64>,
        fade_out_us: Option<u64>,
    },
    SetClipFades {
        clip_id: String,
        fade_in_us: Option<u64>,
        fade_out_us: Option<u64>,
    },
    SetClipVisual {
        clip_id: String,
        visual: QiCutClipVisual,
    },
    SetClipCrop {
        clip_id: String,
        crop: QiCutCrop,
    },
    SetClipMask {
        clip_id: String,
        mask: Option<QiCutMask>,
    },
    SetClipMaskFade {
        clip_id: String,
        fade: Option<QiCutMaskFade>,
    },
    SetClipMaskStroke {
        clip_id: String,
        stroke: Option<QiCutMaskStroke>,
    },
    SetClipAnchor {
        clip_id: String,
        anchor: QiCutTransformAnchor,
    },
    SetClipEffects {
        clip_id: String,
        effects: Vec<QiCutEffect>,
    },
    SetClipColorAdjust {
        clip_id: String,
        color_adjust: QiCutColorAdjust,
    },
    SetClipColorWheels {
        clip_id: String,
        color_wheels: QiCutColorWheels,
    },
    CopyClipColorAdjust {
        source_clip_id: String,
        target_clip_ids: Vec<String>,
    },
    SetClipKeyframes {
        clip_id: String,
        property: QiCutAnimatedProperty,
        keyframes: Vec<QiCutKeyframe>,
    },
    CreateComposition {
        composition: QiCutComposition,
    },
    DeleteComposition {
        composition_id: String,
    },
    AddLayer {
        composition_id: String,
        layer: QiCutLayer,
    },
    DeleteLayer {
        composition_id: String,
        layer_id: String,
    },
    SetLayerVisual {
        layer_id: String,
        visual: QiCutLayerVisual,
    },
    SetLayerCrop {
        layer_id: String,
        crop: QiCutCrop,
    },
    SetLayerMask {
        layer_id: String,
        mask: Option<QiCutMask>,
    },
    SetLayerMaskFade {
        layer_id: String,
        fade: Option<QiCutMaskFade>,
    },
    SetLayerMaskStroke {
        layer_id: String,
        stroke: Option<QiCutMaskStroke>,
    },
    SetLayerAnchor {
        layer_id: String,
        anchor: QiCutTransformAnchor,
    },
    SetLayerContent {
        layer_id: String,
        content: QiCutLayerContent,
    },
    SetTextAnimation {
        layer_id: String,
        animation: Option<QiCutTextAnimation>,
    },
    SetKeyframes {
        composition_id: String,
        layer_id: String,
        property: QiCutAnimatedProperty,
        keyframes: Vec<QiCutKeyframe>,
    },
}

/// A collection of media clips to append to one track in an atomic multi-track edit.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct QiCutTrackClipBatch {
    pub track_id: String,
    pub clips: Vec<QiCutClip>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct QiCutMutationResult {
    pub operation_id: String,
    pub revision_before: u64,
    pub revision_after: u64,
    pub changed_ids: Vec<String>,
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct QiCutHistoryState {
    pub can_undo: bool,
    pub can_redo: bool,
    pub undo_depth: usize,
    pub redo_depth: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct QiCutProjectMigrationReport {
    pub project_id: String,
    pub source_schema_version: u32,
    pub target_schema_version: u32,
    pub changes: Vec<String>,
    pub backup_files: Vec<String>,
    pub migrated_history_snapshots: usize,
}

#[derive(Debug, Error)]
pub enum QiCutCoreError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("project JSON error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("manifest filename must be {QICUT_MANIFEST_NAME}")]
    InvalidManifestName,
    #[error("project validation failed: {diagnostics:?}")]
    InvalidProject { diagnostics: Vec<QiCutDiagnostic> },
    #[error("project revision conflict: expected {expected}, actual {actual}")]
    RevisionConflict { expected: u64, actual: u64 },
    #[error("operation_id was already used with a different command")]
    OperationIdReused,
    #[error("invalid operation: {0}")]
    InvalidOperation(String),
    #[error("asset path must be a safe project-relative file path: {0}")]
    UnsafeAssetPath(String),
    #[error("asset file is missing or resolves outside the project directory: {0}")]
    InvalidAssetPath(String),
    #[error("render output must be a file directly inside the project exports directory: {0}")]
    UnsafeOutputPath(String),
    #[error("render output path resolves outside the project exports directory: {0}")]
    InvalidOutputPath(String),
    #[error("thumbnail cache file name is unsafe: {0}")]
    UnsafeCachePath(String),
    #[error("thumbnail cache path is not a regular file inside the project cache: {0}")]
    InvalidCachePath(String),
    #[error("object not found: {0}")]
    NotFound(String),
    #[error("project state lock is poisoned")]
    Poisoned,
    #[error("durable project history is invalid: {0}")]
    HistoryStateInvalid(String),
    #[error("an interrupted project transaction conflicts with the current manifest")]
    TransactionRecoveryConflict,
    #[error(
        "project manifest changed outside the QiCut lock; refresh the snapshot before retrying"
    )]
    ExternalProjectChange,
}

impl QiCutCoreError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Io(_) => "IO_ERROR",
            Self::Json(_) => "PROJECT_PARSE_ERROR",
            Self::InvalidManifestName => "INVALID_MANIFEST_NAME",
            Self::InvalidProject { .. } => "INVALID_PROJECT",
            Self::RevisionConflict { .. } => "REVISION_CONFLICT",
            Self::OperationIdReused => "OPERATION_ID_REUSED",
            Self::InvalidOperation(_) => "INVALID_OPERATION",
            Self::UnsafeAssetPath(_) | Self::InvalidAssetPath(_) => "ASSET_PATH_ERROR",
            Self::UnsafeOutputPath(_) | Self::InvalidOutputPath(_) => "OUTPUT_PATH_ERROR",
            Self::UnsafeCachePath(_) | Self::InvalidCachePath(_) => "CACHE_PATH_ERROR",
            Self::NotFound(_) => "NOT_FOUND",
            Self::Poisoned => "INTERNAL",
            Self::HistoryStateInvalid(_) => "HISTORY_STATE_ERROR",
            Self::TransactionRecoveryConflict => "TRANSACTION_RECOVERY_CONFLICT",
            Self::ExternalProjectChange => "EXTERNAL_PROJECT_CHANGE",
        }
    }
}

#[derive(Clone)]
pub struct QiCutProjectStore {
    manifest_path: Arc<PathBuf>,
    state: Arc<Mutex<QiCutStoreState>>,
}

struct QiCutStoreState {
    project: QiCutProject,
    receipts: HashMap<String, QiCutCachedReceipt>,
    receipt_order: VecDeque<String>,
    undo_stack: Vec<QiCutProject>,
    redo_stack: Vec<QiCutProject>,
    needs_recovery: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct QiCutCachedReceipt {
    fingerprint: String,
    result: QiCutMutationResult,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct QiCutPersistentHistory {
    schema_version: u32,
    project_id: String,
    project_revision: u64,
    undo_stack: Vec<QiCutProject>,
    redo_stack: Vec<QiCutProject>,
    receipts: HashMap<String, QiCutCachedReceipt>,
    receipt_order: VecDeque<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct QiCutTransactionJournal {
    schema_version: u32,
    base_project: QiCutProject,
    candidate_project: QiCutProject,
    history: QiCutPersistentHistory,
}

impl QiCutProjectStore {
    pub fn open(manifest_path: impl AsRef<Path>) -> Result<Self, QiCutCoreError> {
        let path = manifest_path.as_ref();
        require_qicut_manifest_name(path)?;
        let manifest_path = fs::canonicalize(path)?;
        let project_root = manifest_path
            .parent()
            .ok_or(QiCutCoreError::InvalidManifestName)?;
        let project_lock = qicut_acquire_project_lock(project_root)?;
        Self::open_with_lock(manifest_path, project_lock)
    }

    fn open_with_lock(
        manifest_path: PathBuf,
        _project_lock: fs::File,
    ) -> Result<Self, QiCutCoreError> {
        qicut_migrate_legacy_project_files(&manifest_path)?;
        qicut_recover_pending_transaction(&manifest_path)?;
        let project = qicut_read_project(&manifest_path)?;
        let history = qicut_load_history(&manifest_path, &project)?;

        Ok(Self {
            manifest_path: Arc::new(manifest_path),
            state: Arc::new(Mutex::new(QiCutStoreState {
                project,
                receipts: history.receipts,
                receipt_order: history.receipt_order,
                undo_stack: history.undo_stack,
                redo_stack: history.redo_stack,
                needs_recovery: false,
            })),
        })
    }

    pub fn create(
        manifest_path: impl AsRef<Path>,
        project: QiCutProject,
    ) -> Result<Self, QiCutCoreError> {
        let requested_path = manifest_path.as_ref();
        require_qicut_manifest_name(requested_path)?;
        let requested_parent = requested_path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        fs::create_dir_all(requested_parent)?;
        let project_root = fs::canonicalize(requested_parent)?;
        let path = project_root.join(QICUT_MANIFEST_NAME);
        let project_lock = qicut_acquire_project_lock(&project_root)?;
        if path.exists() {
            return Err(QiCutCoreError::InvalidOperation(
                "project manifest already exists".to_owned(),
            ));
        }
        validate_project(&project)?;
        atomic_write_project(&path, &project)?;
        Self::open_with_lock(path, project_lock)
    }

    pub fn snapshot(&self) -> Result<QiCutProject, QiCutCoreError> {
        let mut state = self.state.lock().map_err(|_| QiCutCoreError::Poisoned)?;
        let _project_lock = qicut_acquire_project_lock(self.project_root()?)?;
        self.refresh_state_from_disk(&mut state)?;
        Ok(state.project.clone())
    }

    pub fn history_state(&self) -> Result<QiCutHistoryState, QiCutCoreError> {
        let mut state = self.state.lock().map_err(|_| QiCutCoreError::Poisoned)?;
        let _project_lock = qicut_acquire_project_lock(self.project_root()?)?;
        self.refresh_state_from_disk(&mut state)?;
        Ok(QiCutHistoryState {
            can_undo: !state.undo_stack.is_empty(),
            can_redo: !state.redo_stack.is_empty(),
            undo_depth: state.undo_stack.len(),
            redo_depth: state.redo_stack.len(),
        })
    }

    fn project_root(&self) -> Result<&Path, QiCutCoreError> {
        self.manifest_path
            .parent()
            .ok_or(QiCutCoreError::InvalidManifestName)
    }

    pub fn manifest_path(&self) -> &Path {
        &self.manifest_path
    }

    pub fn migration_report(&self) -> Result<Option<QiCutProjectMigrationReport>, QiCutCoreError> {
        let project_id = self
            .state
            .lock()
            .map_err(|_| QiCutCoreError::Poisoned)?
            .project
            .project_id
            .clone();
        let path = self.project_root()?.join(QICUT_MIGRATION_REPORT_FILE_NAME);
        if !qicut_state_file_exists(&path)? {
            return Ok(None);
        }
        let report: QiCutProjectMigrationReport = serde_json::from_slice(&fs::read(path)?)?;
        Ok((report.project_id == project_id).then_some(report))
    }

    fn refresh_state_from_disk(&self, state: &mut QiCutStoreState) -> Result<(), QiCutCoreError> {
        qicut_migrate_legacy_project_files(&self.manifest_path)?;
        qicut_recover_pending_transaction(&self.manifest_path)?;
        let project = qicut_read_project(&self.manifest_path)?;
        if state.needs_recovery || state.project != project {
            let history = qicut_load_history(&self.manifest_path, &project)?;
            state.project = project;
            state.receipts = history.receipts;
            state.receipt_order = history.receipt_order;
            state.undo_stack = history.undo_stack;
            state.redo_stack = history.redo_stack;
            state.needs_recovery = false;
        }
        Ok(())
    }

    pub fn resolve_asset_path(&self, relative_path: &str) -> Result<PathBuf, QiCutCoreError> {
        qicut_resolve_asset_path(&self.manifest_path, relative_path)
    }

    pub fn import_media_file(
        &self,
        source_path: impl AsRef<Path>,
        asset_id: &str,
        kind: QiCutAssetKind,
        duration_us: Option<u64>,
        expected_revision: u64,
        operation_id: &str,
    ) -> Result<(QiCutAsset, QiCutMutationResult), QiCutCoreError> {
        self.import_media_file_inner(
            source_path,
            QiCutMediaImportRequest {
                asset_id: asset_id.to_owned(),
                kind,
                duration_us,
                expected_revision,
                operation_id: operation_id.to_owned(),
                provenance: None,
            },
        )
    }

    pub fn import_media_file_with_provenance(
        &self,
        source_path: impl AsRef<Path>,
        request: QiCutMediaImportRequest,
    ) -> Result<(QiCutAsset, QiCutMutationResult), QiCutCoreError> {
        self.import_media_file_inner(source_path, request)
    }

    fn import_media_file_inner(
        &self,
        source_path: impl AsRef<Path>,
        request: QiCutMediaImportRequest,
    ) -> Result<(QiCutAsset, QiCutMutationResult), QiCutCoreError> {
        if request.operation_id.is_empty() || request.operation_id.len() > 128 {
            return Err(QiCutCoreError::InvalidOperation(
                "operation_id must contain 1-128 characters".to_owned(),
            ));
        }
        qicut_validate_asset_id(&request.asset_id)?;
        let source = qicut_canonicalize_local_media_source(source_path.as_ref())?;
        let extension = source
            .extension()
            .and_then(|extension| extension.to_str())
            .filter(|extension| {
                !extension.is_empty()
                    && extension.len() <= 12
                    && extension
                        .bytes()
                        .all(|character| character.is_ascii_alphanumeric())
            })
            .map(str::to_ascii_lowercase);
        let filename = extension.map_or_else(
            || request.asset_id.clone(),
            |extension| format!("{}.{extension}", request.asset_id),
        );
        let relative_path = format!("media/{filename}");
        let project_root = self
            .manifest_path
            .parent()
            .ok_or(QiCutCoreError::InvalidManifestName)?;
        let requested_directory = project_root.join("media");
        fs::create_dir_all(&requested_directory)?;
        let media_directory = fs::canonicalize(requested_directory)?;
        if !media_directory.starts_with(project_root) || !media_directory.is_dir() {
            return Err(QiCutCoreError::InvalidAssetPath(relative_path));
        }
        let destination = media_directory.join(filename);
        let mut created_file = false;
        if destination.exists() {
            let canonical_destination = fs::canonicalize(&destination)?;
            if !canonical_destination.starts_with(&media_directory)
                || !canonical_destination.is_file()
                || !qicut_files_equal(&source, &canonical_destination)?
            {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "managed media path already contains different content: {relative_path}"
                )));
            }
        } else {
            let mut temporary = NamedTempFile::new_in(&media_directory)?;
            let mut source_file = fs::File::open(&source)?;
            std::io::copy(&mut source_file, temporary.as_file_mut())?;
            temporary.as_file().sync_all()?;
            temporary
                .persist_noclobber(&destination)
                .map_err(|error| QiCutCoreError::Io(error.error))?;
            created_file = true;
        }

        let asset = QiCutAsset {
            id: request.asset_id.clone(),
            relative_path,
            kind: request.kind,
            duration_us: request.duration_us,
            provenance: request.provenance,
        };
        let mutation = self.apply(
            &request.operation_id,
            request.expected_revision,
            QiCutEditCommand::RegisterAsset {
                asset: asset.clone(),
            },
        );
        match mutation {
            Ok(mutation) => Ok((asset, mutation)),
            Err(error) => {
                if created_file {
                    let _ = fs::remove_file(destination);
                }
                Err(error)
            }
        }
    }

    /// Validate a `.cube` file or convert a supported CTF/CLF transform, then store an immutable
    /// project-managed `.cube` copy and register it through the normal edit journal.
    pub fn import_lut_file(
        &self,
        source_path: impl AsRef<Path>,
        lut_id: &str,
        expected_revision: u64,
        operation_id: &str,
    ) -> Result<(QiCutLut, QiCutMutationResult), QiCutCoreError> {
        let source = qicut_canonicalize_local_media_source(source_path.as_ref())?;
        let source_format = source
            .extension()
            .and_then(|extension| extension.to_str())
            .map(str::to_ascii_lowercase)
            .ok_or_else(|| {
                QiCutCoreError::InvalidOperation(
                    "3D LUT imports require a .cube, .ctf, or .clf file".to_owned(),
                )
            })?;
        if !matches!(source_format.as_str(), "cube" | "ctf" | "clf") {
            return Err(QiCutCoreError::InvalidOperation(format!(
                "3D LUT imports require a .cube, .ctf, or .clf file (found .{source_format})"
            )));
        }
        let import_format = match source_format.as_str() {
            "cube" => QiCutLutSourceFormat::Cube,
            "ctf" => QiCutLutSourceFormat::Ctf,
            "clf" => QiCutLutSourceFormat::Clf,
            _ => unreachable!("the source format is checked above"),
        };
        let metadata = fs::metadata(&source)?;
        if metadata.len() > 64 * 1024 * 1024 {
            return Err(QiCutCoreError::InvalidOperation(
                "3D LUT exceeds the 67108864 byte limit".to_owned(),
            ));
        }
        let source_text = fs::read_to_string(source)?;
        let cube_text = match source_format.as_str() {
            "cube" => source_text,
            "ctf" | "clf" => qicut_convert_ctf_lut_to_cube(&source_text, &source_format)
                .map_err(QiCutCoreError::InvalidOperation)?,
            _ => unreachable!("the source format is checked above"),
        };
        self.import_lut_text_with_source_format(
            lut_id,
            &cube_text,
            Some(import_format),
            expected_revision,
            operation_id,
        )
    }

    pub fn import_lut_text(
        &self,
        lut_id: &str,
        cube_text: &str,
        expected_revision: u64,
        operation_id: &str,
    ) -> Result<(QiCutLut, QiCutMutationResult), QiCutCoreError> {
        self.import_lut_text_with_source_format(
            lut_id,
            cube_text,
            None,
            expected_revision,
            operation_id,
        )
    }

    fn import_lut_text_with_source_format(
        &self,
        lut_id: &str,
        cube_text: &str,
        source_format: Option<QiCutLutSourceFormat>,
        expected_revision: u64,
        operation_id: &str,
    ) -> Result<(QiCutLut, QiCutMutationResult), QiCutCoreError> {
        if operation_id.is_empty() || operation_id.len() > 128 {
            return Err(QiCutCoreError::InvalidOperation(
                "operation_id must contain 1-128 characters".to_owned(),
            ));
        }
        qicut_validate_asset_id(lut_id)?;
        let metadata = qicut_parse_cube_lut(cube_text).map_err(QiCutCoreError::InvalidOperation)?;
        let relative_path = format!("media/luts/{lut_id}.cube");
        let manifest_parent = self
            .manifest_path
            .parent()
            .ok_or(QiCutCoreError::InvalidManifestName)?;
        let project_root = fs::canonicalize(manifest_parent)?;
        let requested_directory = project_root.join("media").join("luts");
        fs::create_dir_all(&requested_directory)?;
        let lut_directory = fs::canonicalize(requested_directory)?;
        if !lut_directory.starts_with(&project_root) || !lut_directory.is_dir() {
            return Err(QiCutCoreError::InvalidAssetPath(relative_path));
        }
        let destination = lut_directory.join(format!("{lut_id}.cube"));
        let mut created_file = false;
        if destination.exists() {
            let canonical_destination = fs::canonicalize(&destination)?;
            if !canonical_destination.starts_with(&lut_directory)
                || !canonical_destination.is_file()
                || fs::read_to_string(&canonical_destination)? != cube_text
            {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "managed LUT path already contains different content: {relative_path}"
                )));
            }
        } else {
            let mut temporary = NamedTempFile::new_in(&lut_directory)?;
            temporary.write_all(cube_text.as_bytes())?;
            temporary.as_file().sync_all()?;
            temporary
                .persist_noclobber(&destination)
                .map_err(|error| QiCutCoreError::Io(error.error))?;
            created_file = true;
        }

        let lut = QiCutLut {
            id: lut_id.to_owned(),
            title: metadata.title,
            source_format,
            relative_path,
            size: metadata.size,
        };
        match self.apply(
            operation_id,
            expected_revision,
            QiCutEditCommand::RegisterLut { lut: lut.clone() },
        ) {
            Ok(mutation) => Ok((lut, mutation)),
            Err(error) => {
                if created_file {
                    let _ = fs::remove_file(destination);
                }
                Err(error)
            }
        }
    }

    /// Canonicalize a user-selected media file before probing it. This prevents FFprobe from
    /// receiving URLs, UNC paths, or symlinks that point to network shares.
    pub fn canonicalize_local_media_source(
        &self,
        source_path: impl AsRef<Path>,
    ) -> Result<PathBuf, QiCutCoreError> {
        qicut_canonicalize_local_media_source(source_path.as_ref())
    }

    /// Copy replacement media into immutable managed storage and reconnect its stable asset ID.
    /// The previous file stays available so durable undo can restore its manifest path.
    pub fn relink_media_file(
        &self,
        source_path: impl AsRef<Path>,
        asset_id: &str,
        kind: QiCutAssetKind,
        duration_us: Option<u64>,
        expected_revision: u64,
        operation_id: &str,
    ) -> Result<(QiCutAsset, QiCutMutationResult), QiCutCoreError> {
        if operation_id.is_empty() || operation_id.len() > 128 {
            return Err(QiCutCoreError::InvalidOperation(
                "operation_id must contain 1-128 characters".to_owned(),
            ));
        }
        let current = self.snapshot()?;
        let previous = current
            .assets
            .iter()
            .find(|asset| asset.id == asset_id)
            .ok_or_else(|| QiCutCoreError::NotFound(asset_id.to_owned()))?;
        qicut_validate_project_asset_id(asset_id)?;
        if previous.kind != kind {
            return Err(QiCutCoreError::InvalidOperation(format!(
                "replacement media kind must remain {:?} for asset {asset_id}",
                previous.kind
            )));
        }

        let source = qicut_canonicalize_local_media_source(source_path.as_ref())?;
        let project_root = self
            .manifest_path
            .parent()
            .ok_or(QiCutCoreError::InvalidManifestName)?;
        let (relative_path, destination, created_file) =
            qicut_copy_managed_media(&source, project_root, asset_id)?;
        let asset = QiCutAsset {
            id: asset_id.to_owned(),
            relative_path: relative_path.clone(),
            kind,
            duration_us,
            provenance: previous.provenance.clone(),
        };
        let mutation = self.apply(
            operation_id,
            expected_revision,
            QiCutEditCommand::RelinkAsset {
                asset_id: asset_id.to_owned(),
                relative_path,
                kind,
                duration_us,
            },
        );
        match mutation {
            Ok(mutation) => Ok((asset, mutation)),
            Err(error) => {
                if created_file {
                    let _ = fs::remove_file(destination);
                }
                Err(error)
            }
        }
    }

    pub fn resolve_export_path(&self, relative_path: &str) -> Result<PathBuf, QiCutCoreError> {
        let mut components = Path::new(relative_path).components();
        let is_safe = !relative_path.contains('\\')
            && !relative_path.contains(':')
            && matches!(components.next(), Some(Component::Normal(name)) if name == "exports")
            && matches!(components.next(), Some(Component::Normal(_)))
            && components.next().is_none();
        if !is_safe {
            return Err(QiCutCoreError::UnsafeOutputPath(relative_path.to_owned()));
        }

        let project_root = self
            .manifest_path
            .parent()
            .ok_or(QiCutCoreError::InvalidManifestName)?;
        let requested_directory = project_root.join("exports");
        fs::create_dir_all(&requested_directory)?;
        let export_directory = fs::canonicalize(requested_directory)?;
        if !export_directory.starts_with(project_root) || !export_directory.is_dir() {
            return Err(QiCutCoreError::InvalidOutputPath(relative_path.to_owned()));
        }

        let filename = Path::new(relative_path)
            .file_name()
            .ok_or_else(|| QiCutCoreError::UnsafeOutputPath(relative_path.to_owned()))?;
        let output_path = export_directory.join(filename);
        if output_path.exists() {
            let canonical_output = fs::canonicalize(&output_path)?;
            if !canonical_output.starts_with(&export_directory) || !canonical_output.is_file() {
                return Err(QiCutCoreError::InvalidOutputPath(relative_path.to_owned()));
            }
        }
        Ok(output_path)
    }

    /// Resolve one QiCut thumbnail cache file below the project root. Only QiCut-generated
    /// hexadecimal cache names and the PNG/JSON pair are accepted.
    pub fn resolve_thumbnail_cache_path(&self, file_name: &str) -> Result<PathBuf, QiCutCoreError> {
        let valid_extension = [".png", ".json"]
            .into_iter()
            .find(|extension| file_name.ends_with(extension));
        let valid_name = valid_extension.is_some_and(|extension| {
            file_name
                .strip_prefix("QiCut-Thumbnail-")
                .and_then(|stem| stem.strip_suffix(extension))
                .is_some_and(|key| {
                    key.len() == 16 && key.bytes().all(|byte| byte.is_ascii_hexdigit())
                })
        });
        if !valid_name {
            return Err(QiCutCoreError::UnsafeCachePath(file_name.to_owned()));
        }

        let project_root = self
            .manifest_path
            .parent()
            .ok_or(QiCutCoreError::InvalidManifestName)?;
        let project_root = fs::canonicalize(project_root)?;
        let requested_directory = project_root.join("cache").join("thumbnails");
        fs::create_dir_all(&requested_directory)?;
        let cache_directory = fs::canonicalize(requested_directory)?;
        if !cache_directory.starts_with(&project_root) || !cache_directory.is_dir() {
            return Err(QiCutCoreError::InvalidCachePath(file_name.to_owned()));
        }

        let cache_path = cache_directory.join(file_name);
        match fs::symlink_metadata(&cache_path) {
            Ok(metadata) if metadata.is_file() && !metadata.file_type().is_symlink() => {
                Ok(cache_path)
            }
            Ok(_) => Err(QiCutCoreError::InvalidCachePath(file_name.to_owned())),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(cache_path),
            Err(error) => Err(QiCutCoreError::Io(error)),
        }
    }

    /// Resolve one QiCut waveform cache file below the project root.
    pub fn resolve_waveform_cache_path(&self, file_name: &str) -> Result<PathBuf, QiCutCoreError> {
        let valid_name = file_name
            .strip_prefix("QiCut-Waveform-")
            .and_then(|stem| stem.strip_suffix(".json"))
            .is_some_and(|key| key.len() == 16 && key.bytes().all(|byte| byte.is_ascii_hexdigit()));
        if !valid_name {
            return Err(QiCutCoreError::UnsafeCachePath(file_name.to_owned()));
        }

        let project_root = self
            .manifest_path
            .parent()
            .ok_or(QiCutCoreError::InvalidManifestName)?;
        let project_root = fs::canonicalize(project_root)?;
        let requested_directory = project_root.join("cache").join("waveforms");
        fs::create_dir_all(&requested_directory)?;
        let cache_directory = fs::canonicalize(requested_directory)?;
        if !cache_directory.starts_with(&project_root) || !cache_directory.is_dir() {
            return Err(QiCutCoreError::InvalidCachePath(file_name.to_owned()));
        }

        let cache_path = cache_directory.join(file_name);
        match fs::symlink_metadata(&cache_path) {
            Ok(metadata) if metadata.is_file() && !metadata.file_type().is_symlink() => {
                Ok(cache_path)
            }
            Ok(_) => Err(QiCutCoreError::InvalidCachePath(file_name.to_owned())),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(cache_path),
            Err(error) => Err(QiCutCoreError::Io(error)),
        }
    }

    pub fn apply(
        &self,
        operation_id: &str,
        expected_revision: u64,
        command: QiCutEditCommand,
    ) -> Result<QiCutMutationResult, QiCutCoreError> {
        if operation_id.is_empty() || operation_id.len() > 128 {
            return Err(QiCutCoreError::InvalidOperation(
                "operation_id must contain 1-128 characters".to_owned(),
            ));
        }
        let fingerprint = serde_json::to_string(&command)?;
        let mut state = self.state.lock().map_err(|_| QiCutCoreError::Poisoned)?;
        let _project_lock = qicut_acquire_project_lock(self.project_root()?)?;
        self.refresh_state_from_disk(&mut state)?;

        if let Some(receipt) = state.receipts.get(operation_id) {
            if receipt.fingerprint == fingerprint {
                return Ok(receipt.result.clone());
            }
            return Err(QiCutCoreError::OperationIdReused);
        }
        if state.project.revision != expected_revision {
            return Err(QiCutCoreError::RevisionConflict {
                expected: expected_revision,
                actual: state.project.revision,
            });
        }
        match &command {
            QiCutEditCommand::RegisterAsset { asset } => {
                self.resolve_asset_path(&asset.relative_path)?;
            }
            QiCutEditCommand::RegisterLut { lut } => {
                self.resolve_asset_path(&lut.relative_path)?;
            }
            QiCutEditCommand::RelinkAsset { relative_path, .. } => {
                self.resolve_asset_path(relative_path)?;
            }
            _ => {}
        }

        let revision_before = state.project.revision;
        let current_project = state.project.clone();
        let (mut candidate, changed_ids, history_action) = match command {
            QiCutEditCommand::Undo => {
                let previous = state.undo_stack.last().cloned().ok_or_else(|| {
                    QiCutCoreError::InvalidOperation(
                        "there is no project change to undo".to_owned(),
                    )
                })?;
                let changed_ids = vec![previous.project_id.clone()];
                (previous, changed_ids, QiCutHistoryAction::Undo)
            }
            QiCutEditCommand::Redo => {
                let next = state.redo_stack.last().cloned().ok_or_else(|| {
                    QiCutCoreError::InvalidOperation(
                        "there is no project change to redo".to_owned(),
                    )
                })?;
                let changed_ids = vec![next.project_id.clone()];
                (next, changed_ids, QiCutHistoryAction::Redo)
            }
            command => {
                let mut candidate = current_project.clone();
                let changed_ids = apply_command(&mut candidate, command)?;
                (candidate, changed_ids, QiCutHistoryAction::Edit)
            }
        };
        candidate.revision = candidate
            .revision
            .max(revision_before)
            .checked_add(1)
            .ok_or_else(|| QiCutCoreError::InvalidOperation("revision overflow".to_owned()))?;
        validate_project(&candidate)?;

        let mut undo_stack = state.undo_stack.clone();
        let mut redo_stack = state.redo_stack.clone();
        match history_action {
            QiCutHistoryAction::Edit => {
                qicut_push_history(&mut undo_stack, current_project.clone());
                redo_stack.clear();
            }
            QiCutHistoryAction::Undo => {
                undo_stack.pop();
                qicut_push_history(&mut redo_stack, current_project.clone());
            }
            QiCutHistoryAction::Redo => {
                redo_stack.pop();
                qicut_push_history(&mut undo_stack, current_project.clone());
            }
        }

        let result = QiCutMutationResult {
            operation_id: operation_id.to_owned(),
            revision_before,
            revision_after: candidate.revision,
            changed_ids,
        };
        let mut receipts = state.receipts.clone();
        let mut receipt_order = state.receipt_order.clone();
        receipt_order.push_back(operation_id.to_owned());
        receipts.insert(
            operation_id.to_owned(),
            QiCutCachedReceipt {
                fingerprint,
                result: result.clone(),
            },
        );
        while receipt_order.len() > QICUT_RECEIPT_LIMIT {
            if let Some(expired) = receipt_order.pop_front() {
                receipts.remove(&expired);
            }
        }
        let history = QiCutPersistentHistory {
            schema_version: QICUT_HISTORY_SCHEMA_VERSION,
            project_id: candidate.project_id.clone(),
            project_revision: candidate.revision,
            undo_stack: undo_stack.clone(),
            redo_stack: redo_stack.clone(),
            receipts: receipts.clone(),
            receipt_order: receipt_order.clone(),
        };
        let journal = QiCutTransactionJournal {
            schema_version: QICUT_TRANSACTION_SCHEMA_VERSION,
            base_project: current_project,
            candidate_project: candidate.clone(),
            history: history.clone(),
        };

        if qicut_read_project(&self.manifest_path)? != journal.base_project {
            return Err(QiCutCoreError::ExternalProjectChange);
        }

        state.needs_recovery = true;
        qicut_atomic_write_json(&qicut_transaction_path(&self.manifest_path), &journal)?;
        atomic_write_project(&self.manifest_path, &candidate)?;
        qicut_atomic_write_json(&qicut_history_path(&self.manifest_path), &history)?;
        fs::remove_file(qicut_transaction_path(&self.manifest_path))?;

        state.project = candidate;
        state.undo_stack = undo_stack;
        state.redo_stack = redo_stack;
        state.receipts = receipts;
        state.receipt_order = receipt_order;
        state.needs_recovery = false;
        Ok(result)
    }
}

enum QiCutHistoryAction {
    Edit,
    Undo,
    Redo,
}

fn qicut_acquire_project_lock(project_root: &Path) -> Result<fs::File, QiCutCoreError> {
    let lock_path = project_root.join(QICUT_PROJECT_LOCK_FILE_NAME);
    qicut_state_file_exists(&lock_path)?;
    let lock_file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(lock_path)?;
    lock_file.lock().map_err(QiCutCoreError::Io)?;
    Ok(lock_file)
}

fn qicut_history_path(manifest_path: &Path) -> PathBuf {
    manifest_path
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join(QICUT_HISTORY_FILE_NAME)
}

fn qicut_transaction_path(manifest_path: &Path) -> PathBuf {
    manifest_path
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join(QICUT_TRANSACTION_FILE_NAME)
}

fn qicut_migrate_legacy_project_files(manifest_path: &Path) -> Result<(), QiCutCoreError> {
    let manifest_bytes = fs::read(manifest_path)?;
    let (project, manifest_source_version, mut changes) =
        qicut_migrate_legacy_project_bytes(&manifest_bytes)?;
    let manifest_changed = !changes.is_empty();
    if !manifest_changed {
        return Ok(());
    }
    let history_path = qicut_history_path(manifest_path);
    let mut history_value = if qicut_state_file_exists(&history_path)? {
        Some(serde_json::from_slice::<Value>(&fs::read(&history_path)?)?)
    } else {
        None
    };
    let mut migrated_history_snapshots = 0_usize;
    if let Some(history) = history_value.as_mut() {
        for stack_name in ["undo_stack", "redo_stack"] {
            let Some(snapshots) = history.get_mut(stack_name).and_then(Value::as_array_mut) else {
                return Err(QiCutCoreError::HistoryStateInvalid(format!(
                    "{stack_name} is missing or is not an array"
                )));
            };
            for snapshot in snapshots {
                let (migrated, source_version, snapshot_changes) =
                    qicut_migrate_legacy_project_value(snapshot.clone())?;
                if !snapshot_changes.is_empty() {
                    *snapshot = serde_json::to_value(&migrated)?;
                    migrated_history_snapshots += 1;
                    changes.extend(
                        snapshot_changes
                            .into_iter()
                            .map(|change| format!("history {stack_name} snapshot: {change}")),
                    );
                    if source_version != manifest_source_version {
                        changes.push(format!(
                            "history {stack_name} snapshot schema {source_version} migrated alongside the project"
                        ));
                    }
                }
            }
        }
    }
    let history_changed = migrated_history_snapshots > 0;
    if !manifest_changed && !history_changed {
        return Ok(());
    }

    validate_project(&project)?;
    if let Some(history) = history_value.as_ref() {
        let history: QiCutPersistentHistory = serde_json::from_value(history.clone())?;
        qicut_validate_history(&history, &project)?;
    }

    let mut backup_files = Vec::new();
    if manifest_changed {
        backup_files.push(qicut_write_migration_backup(
            manifest_path,
            &manifest_bytes,
        )?);
    }
    if history_changed {
        let history_bytes = fs::read(&history_path)?;
        backup_files.push(qicut_write_migration_backup(&history_path, &history_bytes)?);
    }
    let report_path = manifest_path
        .parent()
        .ok_or(QiCutCoreError::InvalidManifestName)?
        .join(QICUT_MIGRATION_REPORT_FILE_NAME);
    let previous_report = if qicut_state_file_exists(&report_path)? {
        let previous: QiCutProjectMigrationReport =
            serde_json::from_slice(&fs::read(&report_path)?)?;
        (previous.project_id == project.project_id).then_some(previous)
    } else {
        None
    };
    let report = if let Some(previous) = previous_report {
        let mut all_changes = previous.changes;
        all_changes.extend(changes);
        let mut all_backups = previous.backup_files;
        all_backups.extend(backup_files);
        QiCutProjectMigrationReport {
            project_id: project.project_id.clone(),
            source_schema_version: previous.source_schema_version,
            target_schema_version: QICUT_SCHEMA_VERSION,
            changes: all_changes,
            backup_files: all_backups,
            migrated_history_snapshots: previous
                .migrated_history_snapshots
                .saturating_add(migrated_history_snapshots),
        }
    } else {
        QiCutProjectMigrationReport {
            project_id: project.project_id.clone(),
            source_schema_version: manifest_source_version,
            target_schema_version: QICUT_SCHEMA_VERSION,
            changes,
            backup_files,
            migrated_history_snapshots,
        }
    };
    qicut_atomic_write_json(&report_path, &report)?;
    if history_changed {
        let history = history_value.ok_or_else(|| {
            QiCutCoreError::HistoryStateInvalid(
                "migration lost the persistent history document".to_owned(),
            )
        })?;
        qicut_atomic_write_json(&history_path, &history)?;
    }
    atomic_write_project(manifest_path, &project)?;
    Ok(())
}

fn qicut_migrate_legacy_project_bytes(
    bytes: &[u8],
) -> Result<(QiCutProject, u32, Vec<String>), QiCutCoreError> {
    let value: Value = serde_json::from_slice(bytes)?;
    qicut_migrate_legacy_project_value(value)
}

fn qicut_migrate_legacy_project_value(
    mut value: Value,
) -> Result<(QiCutProject, u32, Vec<String>), QiCutCoreError> {
    let object = value.as_object_mut().ok_or_else(|| {
        QiCutCoreError::InvalidOperation("project manifest must be a JSON object".to_owned())
    })?;
    let source_schema_version = match object.get("schema_version") {
        None => 0,
        Some(version) => version
            .as_u64()
            .and_then(|version| u32::try_from(version).ok())
            .ok_or_else(|| {
                QiCutCoreError::InvalidOperation(
                    "project schema_version must be an unsigned 32-bit integer".to_owned(),
                )
            })?,
    };
    if source_schema_version > QICUT_SCHEMA_VERSION {
        return Err(QiCutCoreError::InvalidOperation(format!(
            "project schema {source_schema_version} is newer than QiCut supports ({}); refusing to downgrade it",
            QICUT_SCHEMA_VERSION
        )));
    }
    if source_schema_version == QICUT_SCHEMA_VERSION {
        let project: QiCutProject = serde_json::from_value(value)?;
        return Ok((project, source_schema_version, Vec::new()));
    }

    let expected_format = qicut_project::QICUT_FORMAT_ID;
    match object.get("format_id") {
        Some(Value::String(format_id)) if format_id == expected_format => {}
        None if object.contains_key("project_id")
            && object.contains_key("assets")
            && object.contains_key("sequences")
            && object.contains_key("compositions") =>
        {
            object.insert(
                "format_id".to_owned(),
                Value::String(expected_format.to_owned()),
            );
        }
        _ => {
            return Err(QiCutCoreError::InvalidOperation(
                "unversioned manifest does not match the QiCut project shape".to_owned(),
            ));
        }
    }
    let migration_canvas_id = value
        .get("canvases")
        .is_none()
        .then(|| qicut_migration_canvas_id(&value));
    let object = value.as_object_mut().ok_or_else(|| {
        QiCutCoreError::InvalidOperation("project manifest must be a JSON object".to_owned())
    })?;
    object.insert(
        "schema_version".to_owned(),
        Value::Number(QICUT_SCHEMA_VERSION.into()),
    );
    let mut changes = vec![format!(
        "upgraded unversioned QiCut manifest from schema {source_schema_version} to {QICUT_SCHEMA_VERSION}"
    )];
    if !object.contains_key("revision") {
        object.insert("revision".to_owned(), Value::Number(0.into()));
        changes.push("initialized missing project revision to 0".to_owned());
    }
    if !object.contains_key("luts") {
        object.insert("luts".to_owned(), Value::Array(Vec::new()));
        changes.push("initialized the LUT registry".to_owned());
    }
    if !object.contains_key("canvases") {
        let canvas_id = migration_canvas_id.ok_or_else(|| {
            QiCutCoreError::InvalidOperation("QiCut migration canvas ID is unavailable".to_owned())
        })?;
        let canvases = serde_json::to_value(vec![QiCutCanvasBoard::empty(canvas_id, "Canvas 1")])?;
        object.insert("canvases".to_owned(), canvases);
        changes.push("created the default native Canvas board".to_owned());
    }
    if !object.contains_key("review_annotations") {
        object.insert("review_annotations".to_owned(), Value::Array(Vec::new()));
        changes.push("initialized Review annotations".to_owned());
    }
    let project: QiCutProject = serde_json::from_value(value)?;
    Ok((project, source_schema_version, changes))
}

fn qicut_migration_canvas_id(value: &Value) -> String {
    fn collect_ids(value: &Value, ids: &mut HashSet<String>) {
        match value {
            Value::Array(values) => {
                for value in values {
                    collect_ids(value, ids);
                }
            }
            Value::Object(object) => {
                for (key, value) in object {
                    if matches!(key.as_str(), "id" | "project_id")
                        && let Some(id) = value.as_str()
                    {
                        ids.insert(id.to_owned());
                    }
                    collect_ids(value, ids);
                }
            }
            _ => {}
        }
    }

    let mut ids = HashSet::new();
    collect_ids(value, &mut ids);
    let base = "qicut_migration_canvas";
    if !ids.contains(base) {
        return base.to_owned();
    }
    for suffix in 1_u32..=u32::MAX {
        let candidate = format!("{base}_{suffix}");
        if !ids.contains(&candidate) {
            return candidate;
        }
    }
    unreachable!("QiCut migration exhausted the bounded Canvas ID space")
}

fn qicut_write_migration_backup(path: &Path, bytes: &[u8]) -> Result<String, QiCutCoreError> {
    let parent = path.parent().ok_or(QiCutCoreError::InvalidManifestName)?;
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    for attempt in 0..16_u8 {
        let filename = format!("QiCut-MigrationBackup-{timestamp}-{attempt}.json");
        let backup_path = parent.join(&filename);
        let mut temporary = NamedTempFile::new_in(parent)?;
        temporary.write_all(bytes)?;
        temporary.as_file().sync_all()?;
        match temporary.persist_noclobber(&backup_path) {
            Ok(_) => return Ok(filename),
            Err(error) if error.error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(QiCutCoreError::Io(error.error)),
        }
    }
    Err(QiCutCoreError::InvalidOperation(
        "could not allocate a unique project migration backup name".to_owned(),
    ))
}

fn qicut_read_project(path: &Path) -> Result<QiCutProject, QiCutCoreError> {
    let contents = fs::read(path)?;
    Ok(serde_json::from_slice(&contents)?)
}

fn qicut_load_history(
    manifest_path: &Path,
    project: &QiCutProject,
) -> Result<QiCutPersistentHistory, QiCutCoreError> {
    let history_path = qicut_history_path(manifest_path);
    if !qicut_state_file_exists(&history_path)? {
        return Ok(QiCutPersistentHistory {
            schema_version: QICUT_HISTORY_SCHEMA_VERSION,
            project_id: project.project_id.clone(),
            project_revision: project.revision,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            receipts: HashMap::new(),
            receipt_order: VecDeque::new(),
        });
    }
    let bytes = fs::read(&history_path)?;
    let history: QiCutPersistentHistory = serde_json::from_slice(&bytes)?;
    qicut_validate_history(&history, project)?;
    Ok(history)
}

fn qicut_validate_history(
    history: &QiCutPersistentHistory,
    project: &QiCutProject,
) -> Result<(), QiCutCoreError> {
    if history.schema_version != QICUT_HISTORY_SCHEMA_VERSION
        || history.project_id != project.project_id
        || history.project_revision != project.revision
        || history.undo_stack.len() > QICUT_HISTORY_LIMIT
        || history.redo_stack.len() > QICUT_HISTORY_LIMIT
        || history.receipts.len() > QICUT_RECEIPT_LIMIT
        || history.receipt_order.len() != history.receipts.len()
    {
        return Err(QiCutCoreError::HistoryStateInvalid(
            "metadata, revision, or retention bounds do not match the manifest".to_owned(),
        ));
    }

    for snapshot in history.undo_stack.iter().chain(&history.redo_stack) {
        if snapshot.project_id != project.project_id
            || snapshot.format_id != project.format_id
            || snapshot.schema_version != project.schema_version
        {
            return Err(QiCutCoreError::HistoryStateInvalid(
                "history snapshot has incompatible project identity or schema".to_owned(),
            ));
        }
    }

    let mut ordered_ids = HashSet::with_capacity(history.receipt_order.len());
    for operation_id in &history.receipt_order {
        if !ordered_ids.insert(operation_id)
            || operation_id.is_empty()
            || operation_id.len() > 128
            || !history.receipts.contains_key(operation_id)
            || history.receipts.get(operation_id).is_some_and(|receipt| {
                receipt.result.operation_id != *operation_id
                    || receipt.result.revision_before >= receipt.result.revision_after
                    || receipt.result.revision_after > project.revision
                    || receipt.fingerprint.is_empty()
            })
        {
            return Err(QiCutCoreError::HistoryStateInvalid(
                "operation receipts are duplicated or inconsistent".to_owned(),
            ));
        }
    }
    Ok(())
}

fn qicut_recover_pending_transaction(manifest_path: &Path) -> Result<(), QiCutCoreError> {
    let transaction_path = qicut_transaction_path(manifest_path);
    if !qicut_state_file_exists(&transaction_path)? {
        return Ok(());
    }
    let journal: QiCutTransactionJournal = serde_json::from_slice(&fs::read(&transaction_path)?)?;
    let candidate = &journal.candidate_project;
    let expected_revision = journal.base_project.revision.checked_add(1);
    if journal.schema_version != QICUT_TRANSACTION_SCHEMA_VERSION
        || journal.base_project.project_id != candidate.project_id
        || expected_revision != Some(candidate.revision)
    {
        return Err(QiCutCoreError::TransactionRecoveryConflict);
    }
    validate_project(candidate)?;
    qicut_validate_history(&journal.history, candidate)?;

    let current = qicut_read_project(manifest_path)?;
    if current != journal.base_project && current != journal.candidate_project {
        return Err(QiCutCoreError::TransactionRecoveryConflict);
    }
    atomic_write_project(manifest_path, candidate)?;
    qicut_atomic_write_json(&qicut_history_path(manifest_path), &journal.history)?;
    fs::remove_file(transaction_path)?;
    Ok(())
}

fn qicut_state_file_exists(path: &Path) -> Result<bool, QiCutCoreError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_file() && !metadata.file_type().is_symlink() => Ok(true),
        Ok(_) => Err(QiCutCoreError::HistoryStateInvalid(format!(
            "QiCut state path must be a regular file: {}",
            path.display()
        ))),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(QiCutCoreError::Io(error)),
    }
}

fn qicut_push_history(stack: &mut Vec<QiCutProject>, project: QiCutProject) {
    if stack.len() == QICUT_HISTORY_LIMIT {
        stack.remove(0);
    }
    stack.push(project);
}

fn qicut_project_contains_id(project: &QiCutProject, candidate: &str) -> bool {
    project.project_id == candidate
        || project.assets.iter().any(|asset| asset.id == candidate)
        || project.luts.iter().any(|lut| lut.id == candidate)
        || project.sequences.iter().any(|sequence| {
            sequence.id == candidate
                || sequence.tracks.iter().any(|track| {
                    track.id == candidate
                        || track.clips.iter().any(|clip| clip.id == candidate)
                        || track.captions.iter().any(|cue| cue.id == candidate)
                })
        })
        || project.compositions.iter().any(|composition| {
            composition.id == candidate
                || composition.layers.iter().any(|layer| layer.id == candidate)
        })
        || project.review_annotations.iter().any(|annotation| {
            annotation.id == candidate
                || annotation.replies.iter().any(|reply| reply.id == candidate)
        })
        || project.canvases.iter().any(|board| {
            board.id == candidate
                || board.nodes.iter().any(|node| node.id == candidate)
                || board.edges.iter().any(|edge| edge.id == candidate)
        })
}

fn qicut_canvas_cut_clip_id(board_id: &str, cut_node_id: &str, ordinal: usize) -> String {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in board_id.bytes().chain([0]).chain(cut_node_id.bytes()) {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("canvas_cut_{hash:016x}_{ordinal:04}")
}

fn require_qicut_manifest_name(path: &Path) -> Result<(), QiCutCoreError> {
    if path.file_name().and_then(|name| name.to_str()) == Some(QICUT_MANIFEST_NAME) {
        Ok(())
    } else {
        Err(QiCutCoreError::InvalidManifestName)
    }
}

fn qicut_resolve_asset_path(
    manifest_path: &Path,
    relative_path: &str,
) -> Result<PathBuf, QiCutCoreError> {
    let is_safe = !relative_path.is_empty()
        && !relative_path.contains('\\')
        && !relative_path.contains(':')
        && Path::new(relative_path)
            .components()
            .all(|component| matches!(component, Component::Normal(_)));
    if !is_safe {
        return Err(QiCutCoreError::UnsafeAssetPath(relative_path.to_owned()));
    }

    let project_root = manifest_path
        .parent()
        .ok_or(QiCutCoreError::InvalidManifestName)?;
    let candidate = project_root.join(relative_path);
    let canonical = fs::canonicalize(&candidate)
        .map_err(|_| QiCutCoreError::InvalidAssetPath(relative_path.to_owned()))?;
    if !canonical.starts_with(project_root) || !canonical.is_file() {
        return Err(QiCutCoreError::InvalidAssetPath(relative_path.to_owned()));
    }
    Ok(canonical)
}

fn qicut_validate_asset_id(asset_id: &str) -> Result<(), QiCutCoreError> {
    if asset_id.is_empty()
        || asset_id.len() > 64
        || !asset_id
            .bytes()
            .all(|character| character.is_ascii_alphanumeric() || b"_-".contains(&character))
    {
        return Err(QiCutCoreError::InvalidOperation(
            "asset IDs must contain 1-64 ASCII letters, digits, '_' or '-'".to_owned(),
        ));
    }
    Ok(())
}

fn qicut_validate_project_asset_id(asset_id: &str) -> Result<(), QiCutCoreError> {
    if asset_id.is_empty()
        || asset_id.len() > 128
        || !asset_id
            .bytes()
            .all(|character| character.is_ascii_alphanumeric() || b"._-".contains(&character))
    {
        return Err(QiCutCoreError::InvalidOperation(
            "asset ID cannot be used in a managed media filename".to_owned(),
        ));
    }
    Ok(())
}

fn qicut_is_network_path(path: &Path) -> bool {
    let value = path.to_string_lossy();
    if value.starts_with("//") {
        return true;
    }
    let Some(rest) = value.strip_prefix("\\\\") else {
        return false;
    };
    if let Some(rest) = rest.strip_prefix("?\\") {
        return rest
            .get(..4)
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case("UNC\\"));
    }
    true
}

fn qicut_canonicalize_local_media_source(source_path: &Path) -> Result<PathBuf, QiCutCoreError> {
    if !source_path.is_absolute() || qicut_is_network_path(source_path) {
        return Err(QiCutCoreError::InvalidOperation(
            "media sources require an absolute local file path".to_owned(),
        ));
    }
    let source = fs::canonicalize(source_path)
        .map_err(|_| QiCutCoreError::InvalidAssetPath(source_path.display().to_string()))?;
    if qicut_is_network_path(&source) {
        return Err(QiCutCoreError::InvalidOperation(
            "network paths are not supported for media sources".to_owned(),
        ));
    }
    if !source.is_file() {
        return Err(QiCutCoreError::InvalidAssetPath(
            source.display().to_string(),
        ));
    }
    Ok(source)
}

fn qicut_copy_managed_media(
    source: &Path,
    project_root: &Path,
    asset_id: &str,
) -> Result<(String, PathBuf, bool), QiCutCoreError> {
    let project_root = fs::canonicalize(project_root)?;
    let media_directory = project_root.join("media");
    fs::create_dir_all(&media_directory)?;
    let media_directory = fs::canonicalize(media_directory)?;
    if !media_directory.starts_with(&project_root) || !media_directory.is_dir() {
        return Err(QiCutCoreError::InvalidAssetPath("media".to_owned()));
    }

    let extension = source
        .extension()
        .and_then(|extension| extension.to_str())
        .filter(|extension| {
            !extension.is_empty()
                && extension.len() <= 12
                && extension
                    .bytes()
                    .all(|character| character.is_ascii_alphanumeric())
        })
        .map(str::to_ascii_lowercase);
    let digest = qicut_file_digest(source)?;
    let stem = format!("{asset_id}-{digest:016x}");
    let suffix = extension
        .as_deref()
        .map_or_else(String::new, |extension| format!(".{extension}"));
    let mut collision_suffix = 0_u64;
    loop {
        let filename = if collision_suffix == 0 {
            format!("{stem}{suffix}")
        } else {
            format!("{stem}-{collision_suffix}{suffix}")
        };
        let relative_path = format!("media/{filename}");
        let destination = media_directory.join(filename);
        if destination.exists() {
            let canonical_destination = fs::canonicalize(&destination)?;
            if !canonical_destination.starts_with(&media_directory)
                || !canonical_destination.is_file()
            {
                return Err(QiCutCoreError::InvalidAssetPath(relative_path));
            }
            if qicut_files_equal(source, &canonical_destination)? {
                return Ok((relative_path, canonical_destination, false));
            }
            collision_suffix = collision_suffix.checked_add(1).ok_or_else(|| {
                QiCutCoreError::InvalidOperation(
                    "managed media filename collision limit exceeded".to_owned(),
                )
            })?;
            continue;
        }

        let mut temporary = NamedTempFile::new_in(&media_directory)?;
        let mut source_file = fs::File::open(source)?;
        std::io::copy(&mut source_file, temporary.as_file_mut())?;
        temporary.as_file().sync_all()?;
        match temporary.persist_noclobber(&destination) {
            Ok(_) => return Ok((relative_path, destination, true)),
            Err(error) if error.error.kind() == std::io::ErrorKind::AlreadyExists => {
                drop(error.file);
                let canonical_destination = fs::canonicalize(&destination)
                    .map_err(|_| QiCutCoreError::InvalidAssetPath(relative_path.clone()))?;
                if !canonical_destination.starts_with(&media_directory)
                    || !canonical_destination.is_file()
                {
                    return Err(QiCutCoreError::InvalidAssetPath(relative_path));
                }
                if qicut_files_equal(source, &canonical_destination)? {
                    return Ok((relative_path, canonical_destination, false));
                }
                collision_suffix = collision_suffix.checked_add(1).ok_or_else(|| {
                    QiCutCoreError::InvalidOperation(
                        "managed media filename collision limit exceeded".to_owned(),
                    )
                })?;
                continue;
            }
            Err(error) => return Err(QiCutCoreError::Io(error.error)),
        }
    }
}

fn qicut_file_digest(path: &Path) -> Result<u64, QiCutCoreError> {
    let mut file = fs::File::open(path)?;
    let mut digest = 0xcbf29ce484222325_u64;
    let mut buffer = [0_u8; 64 * 1024];
    loop {
        let count = file.read(&mut buffer)?;
        if count == 0 {
            return Ok(digest);
        }
        for byte in &buffer[..count] {
            digest ^= u64::from(*byte);
            digest = digest.wrapping_mul(0x100000001b3);
        }
    }
}

fn validate_project(project: &QiCutProject) -> Result<(), QiCutCoreError> {
    let diagnostics = project.diagnostics();
    if diagnostics.is_empty() {
        Ok(())
    } else {
        Err(QiCutCoreError::InvalidProject { diagnostics })
    }
}

fn qicut_files_equal(left: &Path, right: &Path) -> Result<bool, QiCutCoreError> {
    let mut left_file = fs::File::open(left)?;
    let mut right_file = fs::File::open(right)?;
    let mut left_buffer = [0_u8; 64 * 1024];
    let mut right_buffer = [0_u8; 64 * 1024];
    loop {
        let left_count = left_file.read(&mut left_buffer)?;
        let right_count = right_file.read(&mut right_buffer)?;
        if left_count != right_count || left_buffer[..left_count] != right_buffer[..right_count] {
            return Ok(false);
        }
        if left_count == 0 {
            return Ok(true);
        }
    }
}

fn atomic_write_project(path: &Path, project: &QiCutProject) -> Result<(), QiCutCoreError> {
    qicut_atomic_write_json(path, project)
}

fn qicut_atomic_write_json<T: Serialize>(path: &Path, value: &T) -> Result<(), QiCutCoreError> {
    let parent = path.parent().ok_or(QiCutCoreError::InvalidManifestName)?;
    let mut temporary = NamedTempFile::new_in(parent)?;
    serde_json::to_writer_pretty(temporary.as_file_mut(), value)?;
    temporary.as_file_mut().write_all(b"\n")?;
    temporary.as_file().sync_all()?;
    temporary
        .persist(path)
        .map_err(|error| QiCutCoreError::Io(error.error))?;
    Ok(())
}

fn apply_command(
    project: &mut QiCutProject,
    command: QiCutEditCommand,
) -> Result<Vec<String>, QiCutCoreError> {
    match command {
        QiCutEditCommand::Undo | QiCutEditCommand::Redo => Err(QiCutCoreError::InvalidOperation(
            "history commands must run through the project store".to_owned(),
        )),
        QiCutEditCommand::ReplaceProjectContent {
            assets,
            sequences,
            compositions,
        } => {
            project.assets = assets;
            project.sequences = sequences;
            project.compositions = compositions;
            project.canvases.clear();
            let canvas_id = (1..=1_000_000_u32)
                .map(|index| format!("canvas_import_{index}"))
                .find(|candidate| !qicut_project_contains_id(project, candidate))
                .ok_or_else(|| {
                    QiCutCoreError::InvalidOperation(
                        "could not assign a unique Canvas board ID".to_owned(),
                    )
                })?;
            project
                .canvases
                .push(QiCutCanvasBoard::empty(canvas_id, "Canvas 1"));
            project.review_annotations.clear();
            Ok(vec![project.project_id.clone()])
        }
        QiCutEditCommand::CreateSequence { sequence } => {
            let sequence_id = sequence.id.clone();
            if qicut_project_contains_id(project, &sequence_id) {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "object ID already exists: {sequence_id}"
                )));
            }
            project.sequences.push(sequence);
            Ok(vec![sequence_id])
        }
        QiCutEditCommand::UpdateSequence {
            sequence_id,
            name,
            width,
            height,
            frame_rate,
            audio_sample_rate,
        } => {
            let sequence = project
                .sequences
                .iter_mut()
                .find(|sequence| sequence.id == sequence_id)
                .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.clone()))?;
            sequence.name = name;
            sequence.width = width;
            sequence.height = height;
            sequence.frame_rate = frame_rate;
            sequence.audio_sample_rate = audio_sample_rate;
            Ok(vec![sequence_id])
        }
        QiCutEditCommand::DeleteSequence { sequence_id } => {
            if project.sequences.len() <= 1 {
                return Err(QiCutCoreError::InvalidOperation(
                    "a project must retain at least one sequence".to_owned(),
                ));
            }
            let index = project
                .sequences
                .iter()
                .position(|sequence| sequence.id == sequence_id)
                .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.clone()))?;
            project.sequences.remove(index);
            let removed_annotation_ids = project
                .review_annotations
                .iter()
                .filter(|annotation| annotation.sequence_id == sequence_id)
                .flat_map(|annotation| {
                    std::iter::once(annotation.id.clone())
                        .chain(annotation.replies.iter().map(|reply| reply.id.clone()))
                })
                .collect::<Vec<_>>();
            project
                .review_annotations
                .retain(|annotation| annotation.sequence_id != sequence_id);
            Ok(std::iter::once(sequence_id)
                .chain(removed_annotation_ids)
                .collect())
        }
        QiCutEditCommand::RegisterAsset { asset } => {
            let changed_id = asset.id.clone();
            project.assets.push(asset);
            Ok(vec![changed_id])
        }
        QiCutEditCommand::RegisterLut { lut } => {
            if qicut_project_contains_id(project, &lut.id) {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "object ID already exists: {}",
                    lut.id
                )));
            }
            let changed_id = lut.id.clone();
            project.luts.push(lut);
            Ok(vec![changed_id])
        }
        QiCutEditCommand::RemoveLut { lut_id } => {
            if project
                .sequences
                .iter()
                .flat_map(|sequence| &sequence.tracks)
                .flat_map(|track| &track.clips)
                .flat_map(|clip| &clip.visual.effects)
                .any(|effect| matches!(effect, QiCutEffect::Lut3d { lut_id: used } if used == &lut_id))
            {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "3D LUT is still used by one or more clips: {lut_id}"
                )));
            }
            let index = project
                .luts
                .iter()
                .position(|lut| lut.id == lut_id)
                .ok_or_else(|| QiCutCoreError::NotFound(lut_id.clone()))?;
            project.luts.remove(index);
            Ok(vec![lut_id])
        }
        QiCutEditCommand::RelinkAsset {
            asset_id,
            relative_path,
            kind,
            duration_us,
        } => {
            let asset = project
                .assets
                .iter_mut()
                .find(|asset| asset.id == asset_id)
                .ok_or_else(|| QiCutCoreError::NotFound(asset_id.clone()))?;
            if asset.kind != kind {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "replacement media kind must remain {:?} for asset {asset_id}",
                    asset.kind
                )));
            }
            asset.relative_path = relative_path;
            asset.duration_us = duration_us;
            Ok(vec![asset_id])
        }
        QiCutEditCommand::AddClips {
            sequence_id,
            track_id,
            clips,
        } => {
            if clips.is_empty() || clips.len() > QICUT_EDIT_CLIP_BATCH_LIMIT {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "clip batch must contain 1-{QICUT_EDIT_CLIP_BATCH_LIMIT} clips"
                )));
            }
            let mut incoming_ids = HashSet::with_capacity(clips.len());
            for clip in &clips {
                if !incoming_ids.insert(clip.id.as_str())
                    || qicut_project_contains_id(project, &clip.id)
                {
                    return Err(QiCutCoreError::InvalidOperation(format!(
                        "object ID already exists in project or batch: {}",
                        clip.id
                    )));
                }
            }
            let sequence = project
                .sequences
                .iter_mut()
                .find(|sequence| sequence.id == sequence_id)
                .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.clone()))?;
            let track = sequence
                .tracks
                .iter_mut()
                .find(|track| track.id == track_id)
                .ok_or_else(|| QiCutCoreError::NotFound(track_id.clone()))?;
            if track.locked {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "track is locked: {track_id}"
                )));
            }
            if track.kind == QiCutTrackKind::Captions {
                return Err(QiCutCoreError::InvalidOperation(
                    "media clips cannot be added to a captions track".to_owned(),
                ));
            }
            let mut changed_ids = Vec::with_capacity(clips.len() + 2);
            changed_ids.push(sequence_id);
            changed_ids.push(track_id);
            for clip in clips {
                changed_ids.push(clip.id.clone());
                track.clips.push(clip);
            }
            Ok(changed_ids)
        }
        QiCutEditCommand::AddClipsToTracks {
            sequence_id,
            batches,
        } => {
            if batches.is_empty() || batches.len() > QICUT_EDIT_CLIP_BATCH_LIMIT {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "multi-track import must contain 1-{} track batches",
                    QICUT_EDIT_CLIP_BATCH_LIMIT
                )));
            }
            let clip_count = batches
                .iter()
                .try_fold(0_usize, |count, batch| count.checked_add(batch.clips.len()));
            let Some(clip_count) = clip_count else {
                return Err(QiCutCoreError::InvalidOperation(
                    "multi-track import clip count overflows".to_owned(),
                ));
            };
            if clip_count == 0 || clip_count > QICUT_EDIT_CLIP_BATCH_LIMIT {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "multi-track import must contain 1-{} clips",
                    QICUT_EDIT_CLIP_BATCH_LIMIT
                )));
            }
            let mut incoming_ids = HashSet::with_capacity(clip_count);
            let mut target_track_ids = HashSet::with_capacity(batches.len());
            for batch in &batches {
                if batch.clips.is_empty() || !target_track_ids.insert(batch.track_id.clone()) {
                    return Err(QiCutCoreError::InvalidOperation(
                        "multi-track import contains an empty or duplicate track batch".to_owned(),
                    ));
                }
                for clip in &batch.clips {
                    if !incoming_ids.insert(clip.id.as_str())
                        || qicut_project_contains_id(project, &clip.id)
                    {
                        return Err(QiCutCoreError::InvalidOperation(format!(
                            "object ID already exists in project or batch: {}",
                            clip.id
                        )));
                    }
                }
            }
            let sequence = project
                .sequences
                .iter()
                .find(|sequence| sequence.id == *sequence_id)
                .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.clone()))?;
            for batch in &batches {
                let track = sequence
                    .tracks
                    .iter()
                    .find(|track| track.id == batch.track_id)
                    .ok_or_else(|| QiCutCoreError::NotFound(batch.track_id.clone()))?;
                if track.locked {
                    return Err(QiCutCoreError::InvalidOperation(format!(
                        "track is locked: {}",
                        track.id
                    )));
                }
                if track.kind == QiCutTrackKind::Captions {
                    return Err(QiCutCoreError::InvalidOperation(format!(
                        "media clips cannot be added to a captions track: {}",
                        track.id
                    )));
                }
            }
            let sequence = project
                .sequences
                .iter_mut()
                .find(|sequence| sequence.id == *sequence_id)
                .expect("sequence was validated before mutation");
            let mut changed_ids = Vec::with_capacity(1 + batches.len() + clip_count);
            changed_ids.push(sequence_id.clone());
            for batch in &batches {
                let track = sequence
                    .tracks
                    .iter_mut()
                    .find(|track| track.id == batch.track_id)
                    .expect("track was validated before mutation");
                changed_ids.push(batch.track_id.clone());
                for clip in &batch.clips {
                    changed_ids.push(clip.id.clone());
                }
                track.clips.extend(batch.clips.iter().cloned());
            }
            Ok(changed_ids)
        }
        QiCutEditCommand::AddClip {
            sequence_id,
            track_id,
            clip,
        } => {
            let sequence = project
                .sequences
                .iter_mut()
                .find(|sequence| sequence.id == sequence_id)
                .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.clone()))?;
            let track = sequence
                .tracks
                .iter_mut()
                .find(|track| track.id == track_id)
                .ok_or_else(|| QiCutCoreError::NotFound(track_id.clone()))?;
            if track.locked {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "track is locked: {track_id}"
                )));
            }
            if track.kind == QiCutTrackKind::Captions {
                return Err(QiCutCoreError::InvalidOperation(
                    "media clips cannot be added to a captions track".to_owned(),
                ));
            }
            let changed_id = clip.id.clone();
            track.clips.push(clip);
            Ok(vec![sequence_id, track_id, changed_id])
        }
        QiCutEditCommand::DuplicateClip {
            clip_id,
            duplicate_clip_id,
            start_us,
        } => {
            if qicut_project_contains_id(project, &duplicate_clip_id) {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "object ID already exists: {duplicate_clip_id}"
                )));
            }
            for sequence in &mut project.sequences {
                for track in &mut sequence.tracks {
                    let Some(clip_index) = track.clips.iter().position(|clip| clip.id == clip_id)
                    else {
                        continue;
                    };
                    if track.locked {
                        return Err(QiCutCoreError::InvalidOperation(format!(
                            "track is locked: {}",
                            track.id
                        )));
                    }
                    let mut duplicate = track.clips[clip_index].clone();
                    duplicate.id = duplicate_clip_id.clone();
                    duplicate.start_us = start_us;
                    track.clips.push(duplicate);
                    return Ok(vec![
                        sequence.id.clone(),
                        track.id.clone(),
                        clip_id,
                        duplicate_clip_id,
                    ]);
                }
            }
            Err(QiCutCoreError::NotFound(clip_id))
        }
        QiCutEditCommand::DuplicateClips {
            sequence_id,
            targets,
        } => qicut_apply_clip_duplicates(project, sequence_id, targets),
        QiCutEditCommand::TrimClip {
            clip_id,
            source_in_us,
            source_out_us,
        } => {
            for sequence in &mut project.sequences {
                for track in &mut sequence.tracks {
                    if let Some(clip) = track.clips.iter_mut().find(|clip| clip.id == clip_id) {
                        if track.locked {
                            return Err(QiCutCoreError::InvalidOperation(format!(
                                "track is locked: {}",
                                track.id
                            )));
                        }
                        clip.source_in_us = source_in_us;
                        clip.source_out_us = source_out_us;
                        if let Some(duration) = clip.timeline_duration_us() {
                            clip.audio_fade_origin_duration_us = duration;
                            clip.audio_fade_offset_us = 0;
                            clip.audio_fade_in_us = clip.audio_fade_in_us.min(duration);
                            clip.audio_fade_out_us = clip.audio_fade_out_us.min(duration);
                            clip.visual_fade_origin_duration_us = duration;
                            clip.visual_fade_offset_us = 0;
                            clip.visual_fade_in_us = clip.visual_fade_in_us.min(duration);
                            clip.visual_fade_out_us = clip.visual_fade_out_us.min(duration);
                        }
                        return Ok(vec![sequence.id.clone(), track.id.clone(), clip_id]);
                    }
                }
            }
            Err(QiCutCoreError::NotFound(clip_id))
        }
        QiCutEditCommand::TrimClipStart {
            clip_id,
            source_in_us,
        } => {
            for sequence in &mut project.sequences {
                for track in &mut sequence.tracks {
                    if let Some(clip_index) = track.clips.iter().position(|clip| clip.id == clip_id)
                    {
                        if track.locked {
                            return Err(QiCutCoreError::InvalidOperation(format!(
                                "track is locked: {}",
                                track.id
                            )));
                        }
                        let clip = &track.clips[clip_index];
                        if source_in_us >= clip.source_out_us {
                            return Err(QiCutCoreError::InvalidOperation(
                                "source in must be before source out".to_owned(),
                            ));
                        }
                        let old_duration = clip.timeline_duration_us().ok_or_else(|| {
                            QiCutCoreError::InvalidOperation(
                                "clip has an invalid source range".to_owned(),
                            )
                        })?;
                        let mut trimmed_clip = clip.clone();
                        trimmed_clip.source_in_us = source_in_us;
                        let new_duration =
                            trimmed_clip.timeline_duration_us().ok_or_else(|| {
                                QiCutCoreError::InvalidOperation(
                                    "clip has an invalid source range".to_owned(),
                                )
                            })?;
                        let old_end = clip.start_us.checked_add(old_duration).ok_or_else(|| {
                            QiCutCoreError::InvalidOperation(
                                "clip timeline range overflows".to_owned(),
                            )
                        })?;
                        let new_start = old_end.checked_sub(new_duration).ok_or_else(|| {
                            QiCutCoreError::InvalidOperation(
                                "trim would move the clip before the start of the sequence"
                                    .to_owned(),
                            )
                        })?;
                        trimmed_clip.start_us = new_start;
                        let base_fade_duration = if clip.audio_fade_origin_duration_us == 0 {
                            old_duration
                        } else {
                            clip.audio_fade_origin_duration_us
                        };
                        if new_duration >= old_duration {
                            let extension_us = new_duration - old_duration;
                            let animation_keyframe_shift =
                                extension_us.saturating_sub(clip.animation_offset_us);
                            trimmed_clip.animation_offset_us =
                                clip.animation_offset_us.saturating_sub(extension_us);
                            if animation_keyframe_shift > 0 {
                                for animation in &mut trimmed_clip.animations {
                                    for keyframe in &mut animation.keyframes {
                                        keyframe.at_us = keyframe
                                            .at_us
                                            .checked_add(animation_keyframe_shift)
                                            .ok_or_else(|| {
                                                QiCutCoreError::InvalidOperation(
                                                    "clip animation time overflows".to_owned(),
                                                )
                                            })?;
                                    }
                                }
                            }
                            trimmed_clip.audio_fade_offset_us =
                                clip.audio_fade_offset_us.saturating_sub(extension_us);
                            let unrepresented_extension =
                                extension_us.saturating_sub(clip.audio_fade_offset_us);
                            trimmed_clip.audio_fade_origin_duration_us = base_fade_duration
                                .checked_add(unrepresented_extension)
                                .ok_or_else(|| {
                                    QiCutCoreError::InvalidOperation(
                                        "clip audio fade time overflows".to_owned(),
                                    )
                                })?;
                            let base_visual_fade_duration =
                                if clip.visual_fade_origin_duration_us == 0 {
                                    old_duration
                                } else {
                                    clip.visual_fade_origin_duration_us
                                };
                            trimmed_clip.visual_fade_offset_us =
                                clip.visual_fade_offset_us.saturating_sub(extension_us);
                            let unrepresented_extension =
                                extension_us.saturating_sub(clip.visual_fade_offset_us);
                            trimmed_clip.visual_fade_origin_duration_us = base_visual_fade_duration
                                .checked_add(unrepresented_extension)
                                .ok_or_else(|| {
                                    QiCutCoreError::InvalidOperation(
                                        "clip visual fade time overflows".to_owned(),
                                    )
                                })?;
                        } else {
                            let trim_us = old_duration - new_duration;
                            trimmed_clip.animation_offset_us = clip
                                .animation_offset_us
                                .checked_add(trim_us)
                                .ok_or_else(|| {
                                    QiCutCoreError::InvalidOperation(
                                        "clip animation time overflows".to_owned(),
                                    )
                                })?;
                            trimmed_clip.audio_fade_origin_duration_us = base_fade_duration;
                            trimmed_clip.audio_fade_offset_us = clip
                                .audio_fade_offset_us
                                .checked_add(trim_us)
                                .ok_or_else(|| {
                                    QiCutCoreError::InvalidOperation(
                                        "clip audio fade time overflows".to_owned(),
                                    )
                                })?;
                            trimmed_clip.visual_fade_origin_duration_us =
                                if clip.visual_fade_origin_duration_us == 0 {
                                    old_duration
                                } else {
                                    clip.visual_fade_origin_duration_us
                                };
                            trimmed_clip.visual_fade_offset_us = clip
                                .visual_fade_offset_us
                                .checked_add(trim_us)
                                .ok_or_else(|| {
                                    QiCutCoreError::InvalidOperation(
                                        "clip visual fade time overflows".to_owned(),
                                    )
                                })?;
                        }
                        track.clips[clip_index] = trimmed_clip;
                        return Ok(vec![sequence.id.clone(), track.id.clone(), clip_id]);
                    }
                }
            }
            Err(QiCutCoreError::NotFound(clip_id))
        }
        QiCutEditCommand::SetClipPlaybackRate {
            clip_id,
            playback_rate,
        } => {
            if !playback_rate.is_valid_playback_rate() {
                return Err(QiCutCoreError::InvalidOperation(
                    "playback rate must be between 0.1× and 100×".to_owned(),
                ));
            }
            for sequence in &mut project.sequences {
                for track in &mut sequence.tracks {
                    let Some(clip_index) = track.clips.iter().position(|clip| clip.id == clip_id)
                    else {
                        continue;
                    };
                    if track.locked {
                        return Err(QiCutCoreError::InvalidOperation(format!(
                            "track is locked: {}",
                            track.id
                        )));
                    }
                    let clip = &mut track.clips[clip_index];
                    let old_duration = clip.timeline_duration_us().ok_or_else(|| {
                        QiCutCoreError::InvalidOperation(
                            "clip has an invalid source range or playback rate".to_owned(),
                        )
                    })?;
                    if u64::from(clip.playback_rate.numerator)
                        * u64::from(playback_rate.denominator)
                        == u64::from(playback_rate.numerator)
                            * u64::from(clip.playback_rate.denominator)
                    {
                        return Ok(vec![sequence.id.clone(), track.id.clone(), clip_id]);
                    }

                    let animation_offset_us = clip.animation_offset_us;
                    clip.playback_rate = playback_rate;
                    let new_duration = clip.timeline_duration_us().ok_or_else(|| {
                        QiCutCoreError::InvalidOperation(
                            "new playback rate produces an invalid clip duration".to_owned(),
                        )
                    })?;
                    let new_animation_end = animation_offset_us
                        .checked_add(new_duration)
                        .ok_or_else(|| {
                            QiCutCoreError::InvalidOperation(
                                "clip animation time overflows after changing playback rate"
                                    .to_owned(),
                            )
                        })?;
                    qicut_retime_clip_animations(
                        &mut clip.animations,
                        animation_offset_us,
                        old_duration,
                        new_duration,
                        new_animation_end,
                    )?;
                    clip.audio_fade_origin_duration_us = clip
                        .audio_fade_offset_us
                        .checked_add(new_duration)
                        .ok_or_else(|| {
                            QiCutCoreError::InvalidOperation(
                                "audio fade time overflows after changing playback rate".to_owned(),
                            )
                        })?
                        .max(clip.audio_fade_in_us)
                        .max(clip.audio_fade_out_us);
                    clip.visual_fade_origin_duration_us = clip
                        .visual_fade_offset_us
                        .checked_add(new_duration)
                        .ok_or_else(|| {
                            QiCutCoreError::InvalidOperation(
                                "picture fade time overflows after changing playback rate"
                                    .to_owned(),
                            )
                        })?
                        .max(clip.visual_fade_in_us)
                        .max(clip.visual_fade_out_us);
                    return Ok(vec![sequence.id.clone(), track.id.clone(), clip_id]);
                }
            }
            Err(QiCutCoreError::NotFound(clip_id))
        }
        QiCutEditCommand::MoveClip { clip_id, start_us } => {
            qicut_apply_clip_move(project, clip_id, start_us)
        }
        QiCutEditCommand::MoveClips {
            sequence_id,
            targets,
        } => qicut_apply_clip_moves(project, sequence_id, targets),
        QiCutEditCommand::MoveClipSnapped {
            clip_id,
            start_us,
            tolerance_us,
        } => {
            let sequence = project
                .sequences
                .iter()
                .find(|sequence| {
                    sequence
                        .tracks
                        .iter()
                        .any(|track| track.clips.iter().any(|clip| clip.id == clip_id))
                })
                .ok_or_else(|| QiCutCoreError::NotFound(clip_id.clone()))?;
            let snapped_start_us =
                qicut_snap_clip_start(sequence, &clip_id, start_us, tolerance_us)
                    .unwrap_or(start_us);
            qicut_apply_clip_move(project, clip_id, snapped_start_us)
        }
        QiCutEditCommand::SplitClip {
            clip_id,
            split_at_us,
            right_clip_id,
        } => {
            if project
                .sequences
                .iter()
                .flat_map(|sequence| &sequence.tracks)
                .flat_map(|track| &track.clips)
                .any(|clip| clip.id == right_clip_id)
            {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "clip ID already exists: {right_clip_id}"
                )));
            }
            for sequence in &mut project.sequences {
                for track in &mut sequence.tracks {
                    let Some(clip_index) = track.clips.iter().position(|clip| clip.id == clip_id)
                    else {
                        continue;
                    };
                    if track.locked {
                        return Err(QiCutCoreError::InvalidOperation(format!(
                            "track is locked: {}",
                            track.id
                        )));
                    }
                    let clip = &track.clips[clip_index];
                    let timeline_offset = split_at_us
                        .checked_sub(clip.start_us)
                        .filter(|offset| *offset > 0)
                        .ok_or_else(|| {
                            QiCutCoreError::InvalidOperation(
                                "split point must be after the clip start".to_owned(),
                            )
                        })?;
                    let timeline_duration = clip.timeline_duration_us().ok_or_else(|| {
                        QiCutCoreError::InvalidOperation(
                            "clip has an invalid source range".to_owned(),
                        )
                    })?;
                    if timeline_offset >= timeline_duration {
                        return Err(QiCutCoreError::InvalidOperation(
                            "split point must be before the clip end".to_owned(),
                        ));
                    }
                    let scaled_source_offset =
                        u128::from(timeline_offset) * u128::from(clip.playback_rate.numerator);
                    let denominator = u128::from(clip.playback_rate.denominator);
                    if scaled_source_offset % denominator != 0 {
                        return Err(QiCutCoreError::InvalidOperation(
                            "split point does not map to an integral source microsecond at this playback rate".to_owned(),
                        ));
                    }
                    let source_offset =
                        u64::try_from(scaled_source_offset / denominator).map_err(|_| {
                            QiCutCoreError::InvalidOperation(
                                "split point exceeds source range".to_owned(),
                            )
                        })?;
                    let source_cut =
                        clip.source_in_us
                            .checked_add(source_offset)
                            .ok_or_else(|| {
                                QiCutCoreError::InvalidOperation(
                                    "split point exceeds source range".to_owned(),
                                )
                            })?;
                    if source_cut <= clip.source_in_us || source_cut >= clip.source_out_us {
                        return Err(QiCutCoreError::InvalidOperation(
                            "split point must leave source media on both sides".to_owned(),
                        ));
                    }
                    let mut right_clip = clip.clone();
                    let fade_origin_duration_us = if clip.audio_fade_origin_duration_us == 0 {
                        timeline_duration
                    } else {
                        clip.audio_fade_origin_duration_us
                    };
                    right_clip.id = right_clip_id.clone();
                    right_clip.start_us = split_at_us;
                    right_clip.source_in_us = source_cut;
                    right_clip.audio_fade_origin_duration_us = fade_origin_duration_us;
                    right_clip.audio_fade_offset_us = clip
                        .audio_fade_offset_us
                        .checked_add(timeline_offset)
                        .ok_or_else(|| {
                            QiCutCoreError::InvalidOperation(
                                "split point exceeds the audio fade time range".to_owned(),
                            )
                        })?;
                    let visual_fade_origin_duration_us = if clip.visual_fade_origin_duration_us == 0
                    {
                        timeline_duration
                    } else {
                        clip.visual_fade_origin_duration_us
                    };
                    right_clip.visual_fade_origin_duration_us = visual_fade_origin_duration_us;
                    right_clip.visual_fade_offset_us = clip
                        .visual_fade_offset_us
                        .checked_add(timeline_offset)
                        .ok_or_else(|| {
                            QiCutCoreError::InvalidOperation(
                                "split point exceeds the visual fade time range".to_owned(),
                            )
                        })?;
                    right_clip.animation_offset_us = right_clip
                        .animation_offset_us
                        .checked_add(timeline_offset)
                        .ok_or_else(|| {
                            QiCutCoreError::InvalidOperation(
                                "split point exceeds the clip animation time range".to_owned(),
                            )
                        })?;
                    qicut_clip_animation_prefix(
                        &mut track.clips[clip_index].animations,
                        right_clip.animation_offset_us,
                    );
                    track.clips[clip_index].audio_fade_origin_duration_us = fade_origin_duration_us;
                    track.clips[clip_index].visual_fade_origin_duration_us =
                        visual_fade_origin_duration_us;
                    track.clips[clip_index].source_out_us = source_cut;
                    track.clips.push(right_clip);
                    return Ok(vec![
                        sequence.id.clone(),
                        track.id.clone(),
                        clip_id,
                        right_clip_id,
                    ]);
                }
            }
            Err(QiCutCoreError::NotFound(clip_id))
        }
        QiCutEditCommand::DeleteClip { clip_id } => {
            for sequence in &mut project.sequences {
                for track in &mut sequence.tracks {
                    if let Some(clip_index) = track.clips.iter().position(|clip| clip.id == clip_id)
                    {
                        if track.locked {
                            return Err(QiCutCoreError::InvalidOperation(format!(
                                "track is locked: {}",
                                track.id
                            )));
                        }
                        track.clips.remove(clip_index);
                        return Ok(vec![sequence.id.clone(), track.id.clone(), clip_id]);
                    }
                }
            }
            Err(QiCutCoreError::NotFound(clip_id))
        }
        QiCutEditCommand::DeleteClips {
            sequence_id,
            clip_ids,
        } => qicut_apply_clip_deletes(project, sequence_id, clip_ids),
        QiCutEditCommand::RippleDeleteClips {
            sequence_id,
            clip_ids,
        } => qicut_apply_clip_ripple_deletes(project, sequence_id, clip_ids),
        QiCutEditCommand::SetClipVisual { clip_id, visual } => {
            for sequence in &mut project.sequences {
                for track in &mut sequence.tracks {
                    if let Some(clip) = track.clips.iter_mut().find(|clip| clip.id == clip_id) {
                        if track.locked {
                            return Err(QiCutCoreError::InvalidOperation(format!(
                                "track is locked: {}",
                                track.id
                            )));
                        }
                        clip.visual = visual;
                        return Ok(vec![sequence.id.clone(), track.id.clone(), clip_id]);
                    }
                }
            }
            Err(QiCutCoreError::NotFound(clip_id))
        }
        QiCutEditCommand::SetClipCrop { clip_id, crop } => {
            for sequence in &mut project.sequences {
                for track in &mut sequence.tracks {
                    if let Some(clip) = track.clips.iter_mut().find(|clip| clip.id == clip_id) {
                        if track.locked {
                            return Err(QiCutCoreError::InvalidOperation(format!(
                                "track is locked: {}",
                                track.id
                            )));
                        }
                        clip.visual.crop = crop;
                        return Ok(vec![sequence.id.clone(), track.id.clone(), clip_id]);
                    }
                }
            }
            Err(QiCutCoreError::NotFound(clip_id))
        }
        QiCutEditCommand::SetClipMask { clip_id, mask } => {
            for sequence in &mut project.sequences {
                for track in &mut sequence.tracks {
                    if let Some(clip) = track.clips.iter_mut().find(|clip| clip.id == clip_id) {
                        if track.locked {
                            return Err(QiCutCoreError::InvalidOperation(format!(
                                "track is locked: {}",
                                track.id
                            )));
                        }
                        clip.visual.mask = mask;
                        if mask.is_none() {
                            clip.visual.mask_stroke = None;
                        }
                        return Ok(vec![sequence.id.clone(), track.id.clone(), clip_id]);
                    }
                }
            }
            Err(QiCutCoreError::NotFound(clip_id))
        }
        QiCutEditCommand::SetClipMaskFade { clip_id, fade } => {
            for sequence in &mut project.sequences {
                for track in &mut sequence.tracks {
                    if let Some(clip) = track.clips.iter_mut().find(|clip| clip.id == clip_id) {
                        if track.locked {
                            return Err(QiCutCoreError::InvalidOperation(format!(
                                "track is locked: {}",
                                track.id
                            )));
                        }
                        clip.visual.mask_fade = fade;
                        return Ok(vec![sequence.id.clone(), track.id.clone(), clip_id]);
                    }
                }
            }
            Err(QiCutCoreError::NotFound(clip_id))
        }
        QiCutEditCommand::SetClipMaskStroke { clip_id, stroke } => {
            for sequence in &mut project.sequences {
                for track in &mut sequence.tracks {
                    if let Some(clip) = track.clips.iter_mut().find(|clip| clip.id == clip_id) {
                        if track.locked {
                            return Err(QiCutCoreError::InvalidOperation(format!(
                                "track is locked: {}",
                                track.id
                            )));
                        }
                        if stroke.is_some() && clip.visual.mask.is_none() {
                            return Err(QiCutCoreError::InvalidOperation(
                                "a mask stroke requires a geometric mask".to_owned(),
                            ));
                        }
                        clip.visual.mask_stroke = stroke;
                        return Ok(vec![sequence.id.clone(), track.id.clone(), clip_id]);
                    }
                }
            }
            Err(QiCutCoreError::NotFound(clip_id))
        }
        QiCutEditCommand::SetClipAnchor { clip_id, anchor } => {
            for sequence in &mut project.sequences {
                for track in &mut sequence.tracks {
                    if let Some(clip) = track.clips.iter_mut().find(|clip| clip.id == clip_id) {
                        if track.locked {
                            return Err(QiCutCoreError::InvalidOperation(format!(
                                "track is locked: {}",
                                track.id
                            )));
                        }
                        clip.visual.anchor = anchor;
                        return Ok(vec![sequence.id.clone(), track.id.clone(), clip_id]);
                    }
                }
            }
            Err(QiCutCoreError::NotFound(clip_id))
        }
        QiCutEditCommand::SetClipEffects { clip_id, effects } => {
            for sequence in &mut project.sequences {
                for track in &mut sequence.tracks {
                    if let Some(clip) = track.clips.iter_mut().find(|clip| clip.id == clip_id) {
                        if track.locked {
                            return Err(QiCutCoreError::InvalidOperation(format!(
                                "track is locked: {}",
                                track.id
                            )));
                        }
                        clip.visual.effects = effects;
                        return Ok(vec![sequence.id.clone(), track.id.clone(), clip_id]);
                    }
                }
            }
            Err(QiCutCoreError::NotFound(clip_id))
        }
        QiCutEditCommand::SetClipColorAdjust {
            clip_id,
            color_adjust,
        } => {
            for sequence in &mut project.sequences {
                for track in &mut sequence.tracks {
                    if let Some(clip) = track.clips.iter_mut().find(|clip| clip.id == clip_id) {
                        if track.locked {
                            return Err(QiCutCoreError::InvalidOperation(format!(
                                "track is locked: {}",
                                track.id
                            )));
                        }
                        if !matches!(track.kind, QiCutTrackKind::Video | QiCutTrackKind::Overlay) {
                            return Err(QiCutCoreError::InvalidOperation(format!(
                                "color adjustments require a video or overlay track: {}",
                                track.id
                            )));
                        }
                        clip.visual.color_adjust = color_adjust;
                        return Ok(vec![sequence.id.clone(), track.id.clone(), clip_id]);
                    }
                }
            }
            Err(QiCutCoreError::NotFound(clip_id))
        }
        QiCutEditCommand::SetClipColorWheels {
            clip_id,
            color_wheels,
        } => {
            for sequence in &mut project.sequences {
                for track in &mut sequence.tracks {
                    if let Some(clip) = track.clips.iter_mut().find(|clip| clip.id == clip_id) {
                        if track.locked {
                            return Err(QiCutCoreError::InvalidOperation(format!(
                                "track is locked: {}",
                                track.id
                            )));
                        }
                        if !matches!(track.kind, QiCutTrackKind::Video | QiCutTrackKind::Overlay) {
                            return Err(QiCutCoreError::InvalidOperation(format!(
                                "color wheels require a video or overlay track: {}",
                                track.id
                            )));
                        }
                        clip.visual.color_wheels = Box::new(color_wheels);
                        return Ok(vec![sequence.id.clone(), track.id.clone(), clip_id]);
                    }
                }
            }
            Err(QiCutCoreError::NotFound(clip_id))
        }
        QiCutEditCommand::CopyClipColorAdjust {
            source_clip_id,
            target_clip_ids,
        } => {
            if target_clip_ids.len() > 1_024 {
                return Err(QiCutCoreError::InvalidOperation(
                    "a color-adjustment copy may target at most 1024 clips".to_owned(),
                ));
            }
            let source = project
                .sequences
                .iter()
                .flat_map(|sequence| &sequence.tracks)
                .find_map(|track| {
                    track
                        .clips
                        .iter()
                        .find(|clip| clip.id == source_clip_id)
                        .map(|clip| (track.kind, clip.visual.color_adjust.clone()))
                })
                .ok_or_else(|| QiCutCoreError::NotFound(source_clip_id.clone()))?;
            if !matches!(source.0, QiCutTrackKind::Video | QiCutTrackKind::Overlay) {
                return Err(QiCutCoreError::InvalidOperation(
                    "color adjustments can only be copied from a video or overlay clip".to_owned(),
                ));
            }
            let mut seen = HashSet::with_capacity(target_clip_ids.len());
            for target_id in &target_clip_ids {
                if !seen.insert(target_id.clone()) {
                    return Err(QiCutCoreError::InvalidOperation(format!(
                        "duplicate color-adjustment target: {target_id}"
                    )));
                }
            }
            let targets = target_clip_ids
                .into_iter()
                .filter(|target_id| target_id != &source_clip_id)
                .collect::<Vec<_>>();
            if targets.is_empty() {
                return Err(QiCutCoreError::InvalidOperation(
                    "choose at least one target clip other than the source".to_owned(),
                ));
            }
            let mut changed_ids = Vec::with_capacity(targets.len() * 3);
            for target_id in targets {
                let mut found = false;
                for sequence in &mut project.sequences {
                    for track in &mut sequence.tracks {
                        if let Some(clip) = track.clips.iter_mut().find(|clip| clip.id == target_id)
                        {
                            if track.locked {
                                return Err(QiCutCoreError::InvalidOperation(format!(
                                    "track is locked: {}",
                                    track.id
                                )));
                            }
                            if !matches!(
                                track.kind,
                                QiCutTrackKind::Video | QiCutTrackKind::Overlay
                            ) {
                                return Err(QiCutCoreError::InvalidOperation(format!(
                                    "color-adjustment targets must use video or overlay tracks: {}",
                                    track.id
                                )));
                            }
                            clip.visual.color_adjust = source.1.clone();
                            changed_ids.extend([
                                sequence.id.clone(),
                                track.id.clone(),
                                clip.id.clone(),
                            ]);
                            found = true;
                            break;
                        }
                    }
                    if found {
                        break;
                    }
                }
                if !found {
                    return Err(QiCutCoreError::NotFound(target_id));
                }
            }
            Ok(changed_ids)
        }
        QiCutEditCommand::SetClipKeyframes {
            clip_id,
            property,
            keyframes,
        } => {
            for sequence in &mut project.sequences {
                for track in &mut sequence.tracks {
                    if let Some(clip) = track.clips.iter_mut().find(|clip| clip.id == clip_id) {
                        if track.locked {
                            return Err(QiCutCoreError::InvalidOperation(format!(
                                "track is locked: {}",
                                track.id
                            )));
                        }
                        if let Some(animation) = clip
                            .animations
                            .iter_mut()
                            .find(|animation| animation.property == property)
                        {
                            animation.keyframes = keyframes;
                        } else {
                            clip.animations.push(QiCutAnimationTrack {
                                property,
                                keyframes,
                            });
                        }
                        return Ok(vec![sequence.id.clone(), track.id.clone(), clip_id]);
                    }
                }
            }
            Err(QiCutCoreError::NotFound(clip_id))
        }
        QiCutEditCommand::SetTrackState {
            track_id,
            enabled,
            muted,
            locked,
        } => {
            if enabled.is_none() && muted.is_none() && locked.is_none() {
                return Err(QiCutCoreError::InvalidOperation(
                    "track state update must set at least one property".to_owned(),
                ));
            }
            for sequence in &mut project.sequences {
                if let Some(track) = sequence
                    .tracks
                    .iter_mut()
                    .find(|track| track.id == track_id)
                {
                    if let Some(enabled) = enabled {
                        track.enabled = enabled;
                    }
                    if let Some(muted) = muted {
                        track.muted = muted;
                    }
                    if let Some(locked) = locked {
                        track.locked = locked;
                    }
                    return Ok(vec![sequence.id.clone(), track_id]);
                }
            }
            Err(QiCutCoreError::NotFound(track_id))
        }
        QiCutEditCommand::CreateTrack {
            sequence_id,
            track_id,
            name,
            kind,
            index,
        } => {
            if qicut_project_contains_id(project, &track_id) {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "object ID already exists: {track_id}"
                )));
            }
            let sequence = project
                .sequences
                .iter_mut()
                .find(|sequence| sequence.id == sequence_id)
                .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.clone()))?;
            let insertion_index = index.unwrap_or(sequence.tracks.len());
            if insertion_index > sequence.tracks.len() {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "track insertion index {insertion_index} exceeds the track count {}",
                    sequence.tracks.len()
                )));
            }
            sequence.tracks.insert(
                insertion_index,
                QiCutTrack {
                    id: track_id.clone(),
                    name,
                    kind,
                    enabled: true,
                    muted: false,
                    locked: false,
                    clips: Vec::new(),
                    captions: Vec::new(),
                    caption_header: None,
                    caption_language: None,
                    caption_label: None,
                    caption_notes: Vec::new(),
                    caption_regions: Vec::new(),
                    caption_styles: Vec::new(),
                },
            );
            Ok(vec![sequence_id, track_id])
        }
        QiCutEditCommand::CreateCaptionTrack {
            sequence_id,
            track,
            index,
        } => {
            if track.kind != QiCutTrackKind::Captions || !track.clips.is_empty() {
                return Err(QiCutCoreError::InvalidOperation(
                    "a new translated track must be a captions track without clips".to_owned(),
                ));
            }
            if qicut_project_contains_id(project, &track.id) {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "object ID already exists: {}",
                    track.id
                )));
            }
            let sequence = project
                .sequences
                .iter_mut()
                .find(|sequence| sequence.id == sequence_id)
                .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.clone()))?;
            let insertion_index = index.unwrap_or(sequence.tracks.len());
            if insertion_index > sequence.tracks.len() {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "track insertion index {insertion_index} exceeds the track count {}",
                    sequence.tracks.len()
                )));
            }
            let track_id = track.id.clone();
            sequence.tracks.insert(insertion_index, track);
            Ok(vec![sequence_id, track_id])
        }
        QiCutEditCommand::DeleteTrack {
            sequence_id,
            track_id,
        } => {
            let sequence = project
                .sequences
                .iter_mut()
                .find(|sequence| sequence.id == sequence_id)
                .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.clone()))?;
            if sequence.tracks.len() <= 1 {
                return Err(QiCutCoreError::InvalidOperation(
                    "a sequence must retain at least one track".to_owned(),
                ));
            }
            let index = sequence
                .tracks
                .iter()
                .position(|track| track.id == track_id)
                .ok_or_else(|| QiCutCoreError::NotFound(track_id.clone()))?;
            if !sequence.tracks[index].clips.is_empty()
                || !sequence.tracks[index].captions.is_empty()
            {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "track {track_id} is not empty; remove its clips and caption cues before removing it"
                )));
            }
            sequence.tracks.remove(index);
            Ok(vec![sequence_id, track_id])
        }
        QiCutEditCommand::SetCaptionCue {
            sequence_id,
            track_id,
            cue,
        } => {
            let sequence = project
                .sequences
                .iter_mut()
                .find(|sequence| sequence.id == sequence_id)
                .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.clone()))?;
            let track = sequence
                .tracks
                .iter_mut()
                .find(|track| track.id == track_id)
                .ok_or_else(|| QiCutCoreError::NotFound(track_id.clone()))?;
            if track.kind != QiCutTrackKind::Captions {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "track {track_id} is not a captions track"
                )));
            }
            if track.locked {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "track is locked: {track_id}"
                )));
            }
            let cue_id = cue.id.clone();
            if let Some(existing) = track
                .captions
                .iter_mut()
                .find(|existing| existing.id == cue_id)
            {
                *existing = cue;
            } else {
                track.captions.push(cue);
            }
            Ok(vec![sequence_id, track_id, cue_id])
        }
        QiCutEditCommand::DeleteCaptionCue {
            sequence_id,
            track_id,
            caption_id,
        } => {
            let sequence = project
                .sequences
                .iter_mut()
                .find(|sequence| sequence.id == sequence_id)
                .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.clone()))?;
            let track = sequence
                .tracks
                .iter_mut()
                .find(|track| track.id == track_id)
                .ok_or_else(|| QiCutCoreError::NotFound(track_id.clone()))?;
            if track.kind != QiCutTrackKind::Captions {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "track {track_id} is not a captions track"
                )));
            }
            if track.locked {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "track is locked: {track_id}"
                )));
            }
            let cue_index = track
                .captions
                .iter()
                .position(|cue| cue.id == caption_id)
                .ok_or_else(|| QiCutCoreError::NotFound(caption_id.clone()))?;
            track.captions.remove(cue_index);
            Ok(vec![sequence_id, track_id, caption_id])
        }
        QiCutEditCommand::SetReviewAnnotation { annotation } => {
            let annotation_id = annotation.id.clone();
            let sequence_id = annotation.sequence_id.clone();
            if let Some(existing) = project
                .review_annotations
                .iter_mut()
                .find(|existing| existing.id == annotation_id)
            {
                let mut annotation = annotation;
                annotation.replies = existing.replies.clone();
                *existing = annotation;
            } else {
                if qicut_project_contains_id(project, &annotation_id) {
                    return Err(QiCutCoreError::InvalidOperation(format!(
                        "object ID already exists: {annotation_id}"
                    )));
                }
                project.review_annotations.push(annotation);
            }
            Ok(vec![sequence_id, annotation_id])
        }
        QiCutEditCommand::DeleteReviewAnnotation { annotation_id } => {
            let index = project
                .review_annotations
                .iter()
                .position(|annotation| annotation.id == annotation_id)
                .ok_or_else(|| QiCutCoreError::NotFound(annotation_id.clone()))?;
            let sequence_id = project.review_annotations[index].sequence_id.clone();
            let reply_ids = project.review_annotations[index]
                .replies
                .iter()
                .map(|reply| reply.id.clone())
                .collect::<Vec<_>>();
            project.review_annotations.remove(index);
            Ok(std::iter::once(sequence_id)
                .chain(std::iter::once(annotation_id))
                .chain(reply_ids)
                .collect())
        }
        QiCutEditCommand::SetReviewReply {
            annotation_id,
            reply,
        } => {
            let annotation_index = project
                .review_annotations
                .iter()
                .position(|annotation| annotation.id == annotation_id)
                .ok_or_else(|| QiCutCoreError::NotFound(annotation_id.clone()))?;
            let sequence_id = project.review_annotations[annotation_index]
                .sequence_id
                .clone();
            if let Some(reply_index) = project.review_annotations[annotation_index]
                .replies
                .iter()
                .position(|existing| existing.id == reply.id)
            {
                project.review_annotations[annotation_index].replies[reply_index] = reply.clone();
            } else {
                if project.review_annotations[annotation_index].replies.len()
                    >= QICUT_REVIEW_REPLY_LIMIT
                {
                    return Err(QiCutCoreError::InvalidOperation(format!(
                        "a review annotation may contain at most {QICUT_REVIEW_REPLY_LIMIT} replies"
                    )));
                }
                if qicut_project_contains_id(project, &reply.id) {
                    return Err(QiCutCoreError::InvalidOperation(format!(
                        "object ID already exists: {}",
                        reply.id
                    )));
                }
                project.review_annotations[annotation_index]
                    .replies
                    .push(reply.clone());
            }
            Ok(vec![sequence_id, annotation_id, reply.id])
        }
        QiCutEditCommand::DeleteReviewReply {
            annotation_id,
            reply_id,
        } => {
            let annotation_index = project
                .review_annotations
                .iter()
                .position(|annotation| annotation.id == annotation_id)
                .ok_or_else(|| QiCutCoreError::NotFound(annotation_id.clone()))?;
            let sequence_id = project.review_annotations[annotation_index]
                .sequence_id
                .clone();
            let reply_index = project.review_annotations[annotation_index]
                .replies
                .iter()
                .position(|reply| reply.id == reply_id)
                .ok_or_else(|| QiCutCoreError::NotFound(reply_id.clone()))?;
            project.review_annotations[annotation_index]
                .replies
                .remove(reply_index);
            Ok(vec![sequence_id, annotation_id, reply_id])
        }
        QiCutEditCommand::ReplaceTrackCaptions {
            sequence_id,
            track_id,
            captions,
            caption_header,
            caption_language,
            caption_label,
            caption_notes,
            caption_regions,
            caption_styles,
        } => {
            let sequence = project
                .sequences
                .iter_mut()
                .find(|sequence| sequence.id == sequence_id)
                .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.clone()))?;
            let track = sequence
                .tracks
                .iter_mut()
                .find(|track| track.id == track_id)
                .ok_or_else(|| QiCutCoreError::NotFound(track_id.clone()))?;
            if track.kind != QiCutTrackKind::Captions {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "track {track_id} is not a captions track"
                )));
            }
            if track.locked {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "track is locked: {track_id}"
                )));
            }
            track.captions = captions;
            track.caption_header = caption_header;
            track.caption_language = caption_language;
            track.caption_label = caption_label;
            track.caption_notes = caption_notes;
            track.caption_regions = caption_regions;
            track.caption_styles = caption_styles;
            Ok(vec![sequence_id, track_id])
        }
        QiCutEditCommand::SetCaptionStyles {
            sequence_id,
            track_id,
            styles,
        } => {
            let sequence = project
                .sequences
                .iter_mut()
                .find(|sequence| sequence.id == sequence_id)
                .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.clone()))?;
            let track = sequence
                .tracks
                .iter_mut()
                .find(|track| track.id == track_id)
                .ok_or_else(|| QiCutCoreError::NotFound(track_id.clone()))?;
            if track.kind != QiCutTrackKind::Captions {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "track {track_id} is not a captions track"
                )));
            }
            if track.locked {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "track is locked: {track_id}"
                )));
            }
            track.caption_styles = styles;
            Ok(vec![sequence_id, track_id])
        }
        QiCutEditCommand::CreateCanvasBoard { board } => {
            if project.canvases.len() >= QICUT_CANVAS_BOARD_LIMIT {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "project already has {QICUT_CANVAS_BOARD_LIMIT} Canvas boards"
                )));
            }
            if !qicut_canvas_id_is_valid(&board.id) || qicut_project_contains_id(project, &board.id)
            {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "Canvas board ID is invalid or already exists: {}",
                    board.id
                )));
            }
            let board_id = board.id.clone();
            project.canvases.push(board);
            Ok(vec![board_id])
        }
        QiCutEditCommand::DeleteCanvasBoard { board_id } => {
            if project.canvases.len() <= 1 {
                return Err(QiCutCoreError::InvalidOperation(
                    "a project must retain at least one Canvas board".to_owned(),
                ));
            }
            let index = project
                .canvases
                .iter()
                .position(|board| board.id == board_id)
                .ok_or_else(|| QiCutCoreError::NotFound(board_id.clone()))?;
            project.canvases.remove(index);
            Ok(vec![board_id])
        }
        QiCutEditCommand::EditCanvasBoard { board_id, edits } => {
            let board = project
                .canvases
                .iter_mut()
                .find(|board| board.id == board_id)
                .ok_or_else(|| QiCutCoreError::NotFound(board_id.clone()))?;
            let mut changed_ids =
                qicut_apply_canvas_edits(board, edits).map_err(QiCutCoreError::InvalidOperation)?;
            changed_ids.push(board_id);
            Ok(changed_ids)
        }
        QiCutEditCommand::AddCanvasCutToTimeline {
            board_id,
            cut_node_id,
            sequence_id,
            track_id,
            start_us,
            still_duration_us,
        } => {
            if !(1_000..=600_000_000).contains(&still_duration_us) {
                return Err(QiCutCoreError::InvalidOperation(
                    "still_duration_us must be between 1000 and 600000000 microseconds".to_owned(),
                ));
            }

            let board = project
                .canvases
                .iter()
                .find(|board| board.id == board_id)
                .ok_or_else(|| QiCutCoreError::NotFound(board_id.clone()))?;
            let cut_node = board
                .nodes
                .iter()
                .find(|node| node.id == cut_node_id)
                .ok_or_else(|| QiCutCoreError::NotFound(cut_node_id.clone()))?;
            if !matches!(cut_node.kind, QiCutCanvasNodeKind::Cut) {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "Canvas node is not a cut-order node: {cut_node_id}"
                )));
            }

            let sequence = project
                .sequences
                .iter()
                .find(|sequence| sequence.id == sequence_id)
                .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.clone()))?;
            let track = sequence
                .tracks
                .iter()
                .find(|track| track.id == track_id)
                .ok_or_else(|| QiCutCoreError::NotFound(track_id.clone()))?;
            if track.locked {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "track is locked: {track_id}"
                )));
            }
            if track.kind == QiCutTrackKind::Captions {
                return Err(QiCutCoreError::InvalidOperation(
                    "Canvas cuts cannot be placed on a captions track".to_owned(),
                ));
            }

            let mut incoming = board
                .edges
                .iter()
                .enumerate()
                .filter(|(_, edge)| edge.to == cut_node_id)
                .collect::<Vec<_>>();
            incoming.sort_by_key(|(index, edge)| (edge.order.unwrap_or(usize::MAX), *index));
            if incoming.is_empty() {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "Canvas cut has no incoming media nodes: {cut_node_id}"
                )));
            }

            let mut clip_plan = Vec::with_capacity(incoming.len());
            for (ordinal, (_, edge)) in incoming.into_iter().enumerate() {
                let source_node = board
                    .nodes
                    .iter()
                    .find(|node| node.id == edge.from)
                    .ok_or_else(|| QiCutCoreError::NotFound(edge.from.clone()))?;
                let asset_id = match &source_node.kind {
                    QiCutCanvasNodeKind::Asset { asset_id, .. } => asset_id,
                    QiCutCanvasNodeKind::Generation { task } => {
                        task.active_asset_id.as_ref().ok_or_else(|| {
                            QiCutCoreError::InvalidOperation(format!(
                                "generation node has no active output asset: {}",
                                source_node.id
                            ))
                        })?
                    }
                    _ => {
                        return Err(QiCutCoreError::InvalidOperation(format!(
                            "Canvas cut input is not a media or completed generation node: {}",
                            source_node.id
                        )));
                    }
                };
                let asset = project
                    .assets
                    .iter()
                    .find(|asset| asset.id == *asset_id)
                    .ok_or_else(|| QiCutCoreError::NotFound(asset_id.clone()))?;
                let is_audio = asset.kind == QiCutAssetKind::Audio;
                if (is_audio && track.kind != QiCutTrackKind::Audio)
                    || (!is_audio
                        && !matches!(track.kind, QiCutTrackKind::Video | QiCutTrackKind::Overlay))
                {
                    return Err(QiCutCoreError::InvalidOperation(format!(
                        "asset {} is incompatible with {:?} track {}",
                        asset.id, track.kind, track_id
                    )));
                }
                let source_duration_us = match asset.kind {
                    QiCutAssetKind::Image => still_duration_us,
                    QiCutAssetKind::Video | QiCutAssetKind::Audio => asset
                        .duration_us
                        .filter(|duration| *duration > 0)
                        .ok_or_else(|| {
                            QiCutCoreError::InvalidOperation(format!(
                                "asset has no usable probed duration: {}",
                                asset.id
                            ))
                        })?,
                };
                if source_duration_us == 0 {
                    return Err(QiCutCoreError::InvalidOperation(format!(
                        "asset duration must be positive: {}",
                        asset.id
                    )));
                }
                let clip_id = qicut_canvas_cut_clip_id(&board_id, &cut_node_id, ordinal);
                if qicut_project_contains_id(project, &clip_id) {
                    return Err(QiCutCoreError::InvalidOperation(format!(
                        "Canvas cut clip ID already exists: {clip_id}"
                    )));
                }
                clip_plan.push((clip_id, asset.id.clone(), source_duration_us));
            }

            let mut next_start_us = start_us;
            let mut clips = Vec::with_capacity(clip_plan.len());
            for (clip_id, asset_id, source_duration_us) in clip_plan {
                let next_end_us =
                    next_start_us
                        .checked_add(source_duration_us)
                        .ok_or_else(|| {
                            QiCutCoreError::InvalidOperation(
                                "Canvas cut timeline placement exceeds the supported time range"
                                    .to_owned(),
                            )
                        })?;
                clips.push(QiCutClip {
                    id: clip_id,
                    source: QiCutClipSource::Asset { asset_id },
                    start_us: next_start_us,
                    source_in_us: 0,
                    source_out_us: source_duration_us,
                    playback_rate: QiCutRational::ONE,
                    enabled: true,
                    audio_gain: 1.0,
                    audio_pan: 0.0,
                    audio_fade_in_us: 0,
                    audio_fade_out_us: 0,
                    audio_fade_origin_duration_us: 0,
                    audio_fade_offset_us: 0,
                    visual_fade_in_us: 0,
                    visual_fade_out_us: 0,
                    visual_fade_origin_duration_us: 0,
                    visual_fade_offset_us: 0,
                    visual: QiCutClipVisual::default(),
                    animations: Vec::new(),
                    animation_offset_us: 0,
                });
                next_start_us = next_end_us;
            }

            let changed_clip_ids = clips.iter().map(|clip| clip.id.clone()).collect::<Vec<_>>();
            let sequence = project
                .sequences
                .iter_mut()
                .find(|sequence| sequence.id == sequence_id)
                .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.clone()))?;
            let track = sequence
                .tracks
                .iter_mut()
                .find(|track| track.id == track_id)
                .ok_or_else(|| QiCutCoreError::NotFound(track_id.clone()))?;
            track.clips.extend(clips);
            let mut changed_ids = vec![sequence_id, track_id, board_id, cut_node_id];
            changed_ids.extend(changed_clip_ids);
            Ok(changed_ids)
        }
        QiCutEditCommand::MoveTrack {
            sequence_id,
            track_id,
            destination_index,
        } => {
            let sequence = project
                .sequences
                .iter_mut()
                .find(|sequence| sequence.id == sequence_id)
                .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.clone()))?;
            if destination_index >= sequence.tracks.len() {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "track destination index {destination_index} is outside the track count {}",
                    sequence.tracks.len()
                )));
            }
            let source_index = sequence
                .tracks
                .iter()
                .position(|track| track.id == track_id)
                .ok_or_else(|| QiCutCoreError::NotFound(track_id.clone()))?;
            let track = sequence.tracks.remove(source_index);
            sequence.tracks.insert(destination_index, track);
            Ok(vec![sequence_id, track_id])
        }
        QiCutEditCommand::SetClipState {
            clip_id,
            enabled,
            audio_gain,
            audio_pan,
        } => {
            if enabled.is_none() && audio_gain.is_none() && audio_pan.is_none() {
                return Err(QiCutCoreError::InvalidOperation(
                    "clip state update must set at least one property".to_owned(),
                ));
            }
            for sequence in &mut project.sequences {
                for track in &mut sequence.tracks {
                    if let Some(clip) = track.clips.iter_mut().find(|clip| clip.id == clip_id) {
                        if track.locked {
                            return Err(QiCutCoreError::InvalidOperation(format!(
                                "track is locked: {}",
                                track.id
                            )));
                        }
                        if let Some(enabled) = enabled {
                            clip.enabled = enabled;
                        }
                        if let Some(audio_gain) = audio_gain {
                            clip.audio_gain = audio_gain;
                        }
                        if let Some(audio_pan) = audio_pan {
                            clip.audio_pan = audio_pan;
                        }
                        return Ok(vec![sequence.id.clone(), track.id.clone(), clip_id]);
                    }
                }
            }
            Err(QiCutCoreError::NotFound(clip_id))
        }
        QiCutEditCommand::SetClipAudioFades {
            clip_id,
            fade_in_us,
            fade_out_us,
        } => {
            if fade_in_us.is_none() && fade_out_us.is_none() {
                return Err(QiCutCoreError::InvalidOperation(
                    "audio fade update must set fade_in_us or fade_out_us".to_owned(),
                ));
            }
            for sequence in &mut project.sequences {
                for track in &mut sequence.tracks {
                    if let Some(clip) = track.clips.iter_mut().find(|clip| clip.id == clip_id) {
                        if track.locked {
                            return Err(QiCutCoreError::InvalidOperation(format!(
                                "track is locked: {}",
                                track.id
                            )));
                        }
                        if let Some(fade_in_us) = fade_in_us {
                            clip.audio_fade_in_us = fade_in_us;
                        }
                        if let Some(fade_out_us) = fade_out_us {
                            clip.audio_fade_out_us = fade_out_us;
                        }
                        clip.audio_fade_origin_duration_us =
                            clip.timeline_duration_us().ok_or_else(|| {
                                QiCutCoreError::InvalidOperation(
                                    "clip has an invalid source range".to_owned(),
                                )
                            })?;
                        clip.audio_fade_offset_us = 0;
                        return Ok(vec![sequence.id.clone(), track.id.clone(), clip_id]);
                    }
                }
            }
            Err(QiCutCoreError::NotFound(clip_id))
        }
        QiCutEditCommand::SetClipVisualFades {
            clip_id,
            fade_in_us,
            fade_out_us,
        } => {
            if fade_in_us.is_none() && fade_out_us.is_none() {
                return Err(QiCutCoreError::InvalidOperation(
                    "visual fade update must set fade_in_us or fade_out_us".to_owned(),
                ));
            }
            for sequence in &mut project.sequences {
                for track in &mut sequence.tracks {
                    if let Some(clip) = track.clips.iter_mut().find(|clip| clip.id == clip_id) {
                        if track.locked {
                            return Err(QiCutCoreError::InvalidOperation(format!(
                                "track is locked: {}",
                                track.id
                            )));
                        }
                        if let Some(fade_in_us) = fade_in_us {
                            clip.visual_fade_in_us = fade_in_us;
                        }
                        if let Some(fade_out_us) = fade_out_us {
                            clip.visual_fade_out_us = fade_out_us;
                        }
                        clip.visual_fade_origin_duration_us =
                            clip.timeline_duration_us().ok_or_else(|| {
                                QiCutCoreError::InvalidOperation(
                                    "clip has an invalid source range".to_owned(),
                                )
                            })?;
                        clip.visual_fade_offset_us = 0;
                        return Ok(vec![sequence.id.clone(), track.id.clone(), clip_id]);
                    }
                }
            }
            Err(QiCutCoreError::NotFound(clip_id))
        }
        QiCutEditCommand::SetClipFades {
            clip_id,
            fade_in_us,
            fade_out_us,
        } => {
            if fade_in_us.is_none() && fade_out_us.is_none() {
                return Err(QiCutCoreError::InvalidOperation(
                    "fade update must set fade_in_us or fade_out_us".to_owned(),
                ));
            }
            for sequence in &mut project.sequences {
                for track in &mut sequence.tracks {
                    if let Some(clip) = track.clips.iter_mut().find(|clip| clip.id == clip_id) {
                        if track.locked {
                            return Err(QiCutCoreError::InvalidOperation(format!(
                                "track is locked: {}",
                                track.id
                            )));
                        }
                        let origin_duration_us = clip.timeline_duration_us().ok_or_else(|| {
                            QiCutCoreError::InvalidOperation(
                                "clip has an invalid source range".to_owned(),
                            )
                        })?;
                        if let Some(fade_in_us) = fade_in_us {
                            clip.audio_fade_in_us = fade_in_us;
                            clip.visual_fade_in_us = fade_in_us;
                        }
                        if let Some(fade_out_us) = fade_out_us {
                            clip.audio_fade_out_us = fade_out_us;
                            clip.visual_fade_out_us = fade_out_us;
                        }
                        clip.audio_fade_origin_duration_us = origin_duration_us;
                        clip.audio_fade_offset_us = 0;
                        clip.visual_fade_origin_duration_us = origin_duration_us;
                        clip.visual_fade_offset_us = 0;
                        return Ok(vec![sequence.id.clone(), track.id.clone(), clip_id]);
                    }
                }
            }
            Err(QiCutCoreError::NotFound(clip_id))
        }
        QiCutEditCommand::CreateComposition { composition } => {
            let changed_id = composition.id.clone();
            project.compositions.push(composition);
            Ok(vec![changed_id])
        }
        QiCutEditCommand::DeleteComposition { composition_id } => {
            let referenced_by_clip = project
                .sequences
                .iter()
                .flat_map(|sequence| &sequence.tracks)
                .flat_map(|track| &track.clips)
                .any(|clip| {
                    matches!(
                        &clip.source,
                        qicut_project::QiCutClipSource::Composition { composition_id: referenced }
                            if referenced == &composition_id
                    )
                });
            let referenced_by_layer = project.compositions.iter().any(|composition| {
                composition.layers.iter().any(|layer| {
                    matches!(
                        &layer.content,
                        QiCutLayerContent::Composition { composition_id: referenced }
                            if referenced == &composition_id
                    )
                })
            });
            if referenced_by_clip || referenced_by_layer {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "composition is still referenced: {composition_id}"
                )));
            }
            let index = project
                .compositions
                .iter()
                .position(|composition| composition.id == composition_id)
                .ok_or_else(|| QiCutCoreError::NotFound(composition_id.clone()))?;
            project.compositions.remove(index);
            Ok(vec![composition_id])
        }
        QiCutEditCommand::AddLayer {
            composition_id,
            layer,
        } => {
            let composition = project
                .compositions
                .iter_mut()
                .find(|item| item.id == composition_id)
                .ok_or_else(|| QiCutCoreError::NotFound(composition_id.clone()))?;
            let changed_id = layer.id.clone();
            composition.layers.push(layer);
            Ok(vec![composition_id, changed_id])
        }
        QiCutEditCommand::DeleteLayer {
            composition_id,
            layer_id,
        } => {
            let composition = project
                .compositions
                .iter_mut()
                .find(|item| item.id == composition_id)
                .ok_or_else(|| QiCutCoreError::NotFound(composition_id.clone()))?;
            let index = composition
                .layers
                .iter()
                .position(|item| item.id == layer_id)
                .ok_or_else(|| QiCutCoreError::NotFound(layer_id.clone()))?;
            composition.layers.remove(index);
            Ok(vec![composition_id, layer_id])
        }
        QiCutEditCommand::SetLayerVisual { layer_id, visual } => {
            for composition in &mut project.compositions {
                if let Some(layer) = composition
                    .layers
                    .iter_mut()
                    .find(|item| item.id == layer_id)
                {
                    layer.visual = visual;
                    return Ok(vec![composition.id.clone(), layer_id]);
                }
            }
            Err(QiCutCoreError::NotFound(layer_id))
        }
        QiCutEditCommand::SetLayerCrop { layer_id, crop } => {
            for composition in &mut project.compositions {
                if let Some(layer) = composition
                    .layers
                    .iter_mut()
                    .find(|layer| layer.id == layer_id)
                {
                    layer.visual.crop = crop;
                    return Ok(vec![composition.id.clone(), layer_id]);
                }
            }
            Err(QiCutCoreError::NotFound(layer_id))
        }
        QiCutEditCommand::SetLayerMask { layer_id, mask } => {
            for composition in &mut project.compositions {
                if let Some(layer) = composition
                    .layers
                    .iter_mut()
                    .find(|layer| layer.id == layer_id)
                {
                    layer.visual.mask = mask;
                    if mask.is_none() {
                        layer.visual.mask_stroke = None;
                    }
                    return Ok(vec![composition.id.clone(), layer_id]);
                }
            }
            Err(QiCutCoreError::NotFound(layer_id))
        }
        QiCutEditCommand::SetLayerMaskFade { layer_id, fade } => {
            for composition in &mut project.compositions {
                if let Some(layer) = composition
                    .layers
                    .iter_mut()
                    .find(|layer| layer.id == layer_id)
                {
                    layer.visual.mask_fade = fade;
                    return Ok(vec![composition.id.clone(), layer_id]);
                }
            }
            Err(QiCutCoreError::NotFound(layer_id))
        }
        QiCutEditCommand::SetLayerMaskStroke { layer_id, stroke } => {
            for composition in &mut project.compositions {
                if let Some(layer) = composition
                    .layers
                    .iter_mut()
                    .find(|layer| layer.id == layer_id)
                {
                    if stroke.is_some() && layer.visual.mask.is_none() {
                        return Err(QiCutCoreError::InvalidOperation(
                            "a mask stroke requires a geometric mask".to_owned(),
                        ));
                    }
                    layer.visual.mask_stroke = stroke;
                    return Ok(vec![composition.id.clone(), layer_id]);
                }
            }
            Err(QiCutCoreError::NotFound(layer_id))
        }
        QiCutEditCommand::SetLayerAnchor { layer_id, anchor } => {
            for composition in &mut project.compositions {
                if let Some(layer) = composition
                    .layers
                    .iter_mut()
                    .find(|layer| layer.id == layer_id)
                {
                    layer.visual.anchor = anchor;
                    return Ok(vec![composition.id.clone(), layer_id]);
                }
            }
            Err(QiCutCoreError::NotFound(layer_id))
        }
        QiCutEditCommand::SetLayerContent { layer_id, content } => {
            for composition in &mut project.compositions {
                if let Some(layer) = composition
                    .layers
                    .iter_mut()
                    .find(|item| item.id == layer_id)
                {
                    layer.content = content;
                    if !matches!(&layer.content, QiCutLayerContent::Text { .. }) {
                        layer.text_animation = None;
                        layer
                            .animations
                            .retain(|animation| animation.property != QiCutAnimatedProperty::Text);
                    }
                    return Ok(vec![composition.id.clone(), layer_id]);
                }
            }
            Err(QiCutCoreError::NotFound(layer_id))
        }
        QiCutEditCommand::SetTextAnimation {
            layer_id,
            animation,
        } => {
            for composition in &mut project.compositions {
                if let Some(layer) = composition
                    .layers
                    .iter_mut()
                    .find(|item| item.id == layer_id)
                {
                    layer.text_animation = animation;
                    return Ok(vec![composition.id.clone(), layer_id]);
                }
            }
            Err(QiCutCoreError::NotFound(layer_id))
        }
        QiCutEditCommand::SetKeyframes {
            composition_id,
            layer_id,
            property,
            keyframes,
        } => {
            let composition = project
                .compositions
                .iter_mut()
                .find(|item| item.id == composition_id)
                .ok_or_else(|| QiCutCoreError::NotFound(composition_id.clone()))?;
            let layer = composition
                .layers
                .iter_mut()
                .find(|item| item.id == layer_id)
                .ok_or_else(|| QiCutCoreError::NotFound(layer_id.clone()))?;
            if let Some(track) = layer
                .animations
                .iter_mut()
                .find(|track| track.property == property)
            {
                track.keyframes = keyframes;
            } else {
                layer.animations.push(QiCutAnimationTrack {
                    property,
                    keyframes,
                });
            }
            Ok(vec![composition_id, layer_id])
        }
    }
}

fn qicut_apply_clip_move(
    project: &mut QiCutProject,
    clip_id: String,
    start_us: u64,
) -> Result<Vec<String>, QiCutCoreError> {
    for sequence in &mut project.sequences {
        for track in &mut sequence.tracks {
            if let Some(clip) = track.clips.iter_mut().find(|clip| clip.id == clip_id) {
                if track.locked {
                    return Err(QiCutCoreError::InvalidOperation(format!(
                        "track is locked: {}",
                        track.id
                    )));
                }
                clip.start_us = start_us;
                return Ok(vec![sequence.id.clone(), track.id.clone(), clip_id]);
            }
        }
    }
    Err(QiCutCoreError::NotFound(clip_id))
}

fn qicut_apply_clip_moves(
    project: &mut QiCutProject,
    sequence_id: String,
    targets: Vec<QiCutClipMoveTarget>,
) -> Result<Vec<String>, QiCutCoreError> {
    if targets.is_empty() || targets.len() > QICUT_EDIT_CLIP_BATCH_LIMIT {
        return Err(QiCutCoreError::InvalidOperation(format!(
            "clip move batch must contain 1-{QICUT_EDIT_CLIP_BATCH_LIMIT} clips"
        )));
    }

    let mut target_starts = HashMap::with_capacity(targets.len());
    let mut changed_ids = Vec::with_capacity(targets.len() * 2 + 1);
    let mut changed_track_ids = HashSet::with_capacity(targets.len());
    changed_ids.push(sequence_id.clone());

    {
        let sequence = project
            .sequences
            .iter()
            .find(|sequence| sequence.id == sequence_id)
            .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.clone()))?;

        for target in &targets {
            if target_starts
                .insert(target.clip_id.as_str(), target.start_us)
                .is_some()
            {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "clip appears more than once in move batch: {}",
                    target.clip_id
                )));
            }

            let track = sequence
                .tracks
                .iter()
                .find(|track| track.clips.iter().any(|clip| clip.id == target.clip_id))
                .ok_or_else(|| QiCutCoreError::NotFound(target.clip_id.clone()))?;
            if track.locked {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "track is locked: {}",
                    track.id
                )));
            }
            if changed_track_ids.insert(track.id.as_str()) {
                changed_ids.push(track.id.clone());
            }
            changed_ids.push(target.clip_id.clone());
        }
    }

    let sequence = project
        .sequences
        .iter_mut()
        .find(|sequence| sequence.id == sequence_id)
        .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.clone()))?;
    for track in &mut sequence.tracks {
        for clip in &mut track.clips {
            if let Some(start_us) = target_starts.get(clip.id.as_str()) {
                clip.start_us = *start_us;
            }
        }
    }
    Ok(changed_ids)
}

fn qicut_apply_clip_deletes(
    project: &mut QiCutProject,
    sequence_id: String,
    clip_ids: Vec<String>,
) -> Result<Vec<String>, QiCutCoreError> {
    if clip_ids.is_empty() || clip_ids.len() > QICUT_EDIT_CLIP_BATCH_LIMIT {
        return Err(QiCutCoreError::InvalidOperation(format!(
            "clip delete batch must contain 1-{QICUT_EDIT_CLIP_BATCH_LIMIT} clips"
        )));
    }

    let mut requested_ids = HashSet::with_capacity(clip_ids.len());
    let mut changed_track_ids = HashSet::with_capacity(clip_ids.len());
    let mut changed_ids = Vec::with_capacity(clip_ids.len() * 2 + 1);
    changed_ids.push(sequence_id.clone());
    {
        let sequence = project
            .sequences
            .iter()
            .find(|sequence| sequence.id == sequence_id)
            .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.clone()))?;
        for clip_id in &clip_ids {
            if !requested_ids.insert(clip_id.as_str()) {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "clip appears more than once in delete batch: {clip_id}"
                )));
            }
            let track = sequence
                .tracks
                .iter()
                .find(|track| track.clips.iter().any(|clip| clip.id == *clip_id))
                .ok_or_else(|| QiCutCoreError::NotFound(clip_id.clone()))?;
            if track.locked {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "track is locked: {}",
                    track.id
                )));
            }
            if changed_track_ids.insert(track.id.as_str()) {
                changed_ids.push(track.id.clone());
            }
            changed_ids.push(clip_id.clone());
        }
    }

    let sequence = project
        .sequences
        .iter_mut()
        .find(|sequence| sequence.id == sequence_id)
        .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.clone()))?;
    for track in &mut sequence.tracks {
        track
            .clips
            .retain(|clip| !requested_ids.contains(clip.id.as_str()));
    }
    Ok(changed_ids)
}

fn qicut_apply_clip_ripple_deletes(
    project: &mut QiCutProject,
    sequence_id: String,
    clip_ids: Vec<String>,
) -> Result<Vec<String>, QiCutCoreError> {
    if clip_ids.is_empty() || clip_ids.len() > QICUT_EDIT_CLIP_BATCH_LIMIT {
        return Err(QiCutCoreError::InvalidOperation(format!(
            "ripple delete batch must contain 1-{QICUT_EDIT_CLIP_BATCH_LIMIT} clips"
        )));
    }

    let mut requested_ids = HashSet::with_capacity(clip_ids.len());
    let mut spans_by_track = HashMap::<String, Vec<(u64, u64)>>::new();
    let mut changed_ids = Vec::with_capacity(clip_ids.len() * 3 + 1);
    let mut changed_track_ids = HashSet::with_capacity(clip_ids.len());
    changed_ids.push(sequence_id.clone());
    {
        let sequence = project
            .sequences
            .iter()
            .find(|sequence| sequence.id == sequence_id)
            .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.clone()))?;
        for clip_id in &clip_ids {
            if !requested_ids.insert(clip_id.as_str()) {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "clip appears more than once in ripple delete batch: {clip_id}"
                )));
            }
            let track = sequence
                .tracks
                .iter()
                .find(|track| track.clips.iter().any(|clip| clip.id == *clip_id))
                .ok_or_else(|| QiCutCoreError::NotFound(clip_id.clone()))?;
            if track.locked {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "track is locked: {}",
                    track.id
                )));
            }
            let clip = track
                .clips
                .iter()
                .find(|clip| clip.id == *clip_id)
                .ok_or_else(|| QiCutCoreError::NotFound(clip_id.clone()))?;
            let duration_us = clip.timeline_duration_us().ok_or_else(|| {
                QiCutCoreError::InvalidOperation(format!(
                    "clip '{}' has an invalid timeline duration",
                    clip.id
                ))
            })?;
            let end_us = clip.start_us.checked_add(duration_us).ok_or_else(|| {
                QiCutCoreError::InvalidOperation(format!(
                    "clip '{}' timeline end overflows",
                    clip.id
                ))
            })?;
            spans_by_track
                .entry(track.id.clone())
                .or_default()
                .push((clip.start_us, end_us));
            if changed_track_ids.insert(track.id.as_str()) {
                changed_ids.push(track.id.clone());
            }
            changed_ids.push(clip_id.clone());
        }
    }

    for spans in spans_by_track.values_mut() {
        spans.sort_unstable();
        let mut merged = Vec::<(u64, u64)>::with_capacity(spans.len());
        for (start_us, end_us) in spans.drain(..) {
            if let Some(last) = merged.last_mut()
                && start_us <= last.1
            {
                last.1 = last.1.max(end_us);
            } else {
                merged.push((start_us, end_us));
            }
        }
        *spans = merged;
    }

    let sequence = project
        .sequences
        .iter_mut()
        .find(|sequence| sequence.id == sequence_id)
        .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.clone()))?;
    for track in &mut sequence.tracks {
        let Some(spans) = spans_by_track.get(&track.id) else {
            continue;
        };
        for clip in &mut track.clips {
            if requested_ids.contains(clip.id.as_str()) {
                continue;
            }
            let duration_us = clip.timeline_duration_us().ok_or_else(|| {
                QiCutCoreError::InvalidOperation(format!(
                    "clip '{}' has an invalid timeline duration",
                    clip.id
                ))
            })?;
            let end_us = clip.start_us.checked_add(duration_us).ok_or_else(|| {
                QiCutCoreError::InvalidOperation(format!(
                    "clip '{}' timeline end overflows",
                    clip.id
                ))
            })?;
            let mut shift_us = 0_u64;
            for (span_start_us, span_end_us) in spans {
                if end_us <= *span_start_us {
                    break;
                }
                if clip.start_us >= *span_end_us {
                    shift_us = shift_us
                        .checked_add(span_end_us - span_start_us)
                        .ok_or_else(|| {
                            QiCutCoreError::InvalidOperation(
                                "ripple delete duration exceeds the timeline range".to_owned(),
                            )
                        })?;
                } else {
                    return Err(QiCutCoreError::InvalidOperation(format!(
                        "ripple delete span intersects unselected clip '{}'; select or trim it first",
                        clip.id
                    )));
                }
            }
            if shift_us > 0 {
                clip.start_us = clip.start_us.checked_sub(shift_us).ok_or_else(|| {
                    QiCutCoreError::InvalidOperation(format!(
                        "ripple delete would move clip '{}' before the sequence start",
                        clip.id
                    ))
                })?;
                changed_ids.push(clip.id.clone());
            }
        }
        track
            .clips
            .retain(|clip| !requested_ids.contains(clip.id.as_str()));
    }
    Ok(changed_ids)
}

fn qicut_apply_clip_duplicates(
    project: &mut QiCutProject,
    sequence_id: String,
    targets: Vec<QiCutClipDuplicateTarget>,
) -> Result<Vec<String>, QiCutCoreError> {
    if targets.is_empty() || targets.len() > QICUT_EDIT_CLIP_BATCH_LIMIT {
        return Err(QiCutCoreError::InvalidOperation(format!(
            "clip duplicate batch must contain 1-{QICUT_EDIT_CLIP_BATCH_LIMIT} clips"
        )));
    }

    let mut incoming_ids = HashSet::with_capacity(targets.len());
    let mut changed_track_ids = HashSet::with_capacity(targets.len());
    let mut prepared = Vec::with_capacity(targets.len());
    let mut changed_ids = Vec::with_capacity(targets.len() * 3 + 1);
    changed_ids.push(sequence_id.clone());
    {
        let sequence = project
            .sequences
            .iter()
            .find(|sequence| sequence.id == sequence_id)
            .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.clone()))?;
        for target in &targets {
            if !incoming_ids.insert(target.duplicate_clip_id.as_str())
                || qicut_project_contains_id(project, &target.duplicate_clip_id)
            {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "object ID already exists in project or batch: {}",
                    target.duplicate_clip_id
                )));
            }
            let (track, source_clip) = sequence
                .tracks
                .iter()
                .find_map(|track| {
                    track
                        .clips
                        .iter()
                        .find(|clip| clip.id == target.clip_id)
                        .map(|clip| (track, clip))
                })
                .ok_or_else(|| QiCutCoreError::NotFound(target.clip_id.clone()))?;
            if track.locked {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "track is locked: {}",
                    track.id
                )));
            }
            if changed_track_ids.insert(track.id.as_str()) {
                changed_ids.push(track.id.clone());
            }
            changed_ids.push(target.clip_id.clone());
            changed_ids.push(target.duplicate_clip_id.clone());
            prepared.push((target.clone(), track.id.clone(), source_clip.clone()));
        }
    }

    let sequence = project
        .sequences
        .iter_mut()
        .find(|sequence| sequence.id == sequence_id)
        .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.clone()))?;
    for (target, track_id, mut duplicate) in prepared {
        duplicate.id = target.duplicate_clip_id;
        duplicate.start_us = target.start_us;
        let track = sequence
            .tracks
            .iter_mut()
            .find(|track| track.id == track_id)
            .ok_or_else(|| QiCutCoreError::NotFound(track_id.clone()))?;
        track.clips.push(duplicate);
    }
    Ok(changed_ids)
}

fn qicut_retime_clip_animations(
    animations: &mut [QiCutAnimationTrack],
    animation_offset_us: u64,
    old_duration_us: u64,
    new_duration_us: u64,
    new_animation_end_us: u64,
) -> Result<(), QiCutCoreError> {
    if old_duration_us == 0 || old_duration_us == new_duration_us {
        return Ok(());
    }
    let mut replacements = Vec::with_capacity(animations.len());
    for animation in animations.iter() {
        let mut keyframes = animation.keyframes.clone();
        let mut previous_time = None;
        for keyframe in &mut keyframes {
            if keyframe.at_us > animation_offset_us {
                let clip_local_time = keyframe.at_us - animation_offset_us;
                let scaled_time = u128::from(clip_local_time) * u128::from(new_duration_us)
                    / u128::from(old_duration_us);
                keyframe.at_us = animation_offset_us
                    .checked_add(u64::try_from(scaled_time).map_err(|_| {
                        QiCutCoreError::InvalidOperation(
                            "clip animation time exceeds the supported range".to_owned(),
                        )
                    })?)
                    .ok_or_else(|| {
                        QiCutCoreError::InvalidOperation(
                            "clip animation time exceeds the supported range".to_owned(),
                        )
                    })?;
            }
            if let Some(previous_time) = previous_time
                && keyframe.at_us <= previous_time
            {
                return Err(QiCutCoreError::InvalidOperation(
                    "playback-rate change would collapse animation keyframes onto the same timestamp"
                        .to_owned(),
                ));
            }
            if keyframe.at_us > new_animation_end_us {
                return Err(QiCutCoreError::InvalidOperation(
                    "playback-rate change would move an animation keyframe beyond the clip end"
                        .to_owned(),
                ));
            }
            previous_time = Some(keyframe.at_us);
        }
        replacements.push(keyframes);
    }
    for (animation, keyframes) in animations.iter_mut().zip(replacements) {
        animation.keyframes = keyframes;
    }
    Ok(())
}

fn qicut_clip_animation_prefix(animations: &mut [QiCutAnimationTrack], split_time_us: u64) {
    for animation in animations {
        let sampled = animation.sample(split_time_us);
        animation
            .keyframes
            .retain(|keyframe| keyframe.at_us <= split_time_us);
        if let Some(value) = sampled
            && animation
                .keyframes
                .last()
                .is_none_or(|keyframe| keyframe.at_us < split_time_us)
        {
            animation.keyframes.push(QiCutKeyframe {
                at_us: split_time_us,
                value,
                easing: QiCutEasing::Hold,
                bezier: None,
            });
        }
    }
}

#[allow(dead_code)]
fn _qicut_format_guard() -> &'static str {
    QICUT_PRODUCT_MARKER
}

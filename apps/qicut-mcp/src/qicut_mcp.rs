//! QiCut MCP tools. This adapter contains no editing rules of its own.

use std::{
    collections::HashSet,
    fs,
    io::Write,
    sync::{
        Arc,
        atomic::{AtomicU8, AtomicU64, Ordering},
    },
    time::{SystemTime, UNIX_EPOCH},
};

use crate::qicut_guides;
#[path = "QiCutRenderJobs.rs"]
mod qicut_render_jobs;
use qicut_core::{
    QICUT_DESKTOP_CONTEXT_FILE_NAME, QiCutEditCommand, QiCutMediaImportRequest, QiCutProjectStore,
};
use qicut_ipc::{
    QICUT_DESKTOP_IPC_SCHEMA_VERSION, QiCutDesktopIpcEndpoint, QiCutPlaybackAction,
    QiCutPlaybackControlRequest, qicut_send_playback_control,
};
use qicut_media::{
    QiCutMediaProbe, qicut_analyze_media_import, qicut_builtin_sound, qicut_search_builtin_sounds,
    qicut_search_local_media,
};
use qicut_openfilm::QiCutOpenFilmImporter;
use qicut_project::{
    QICUT_PRODUCT_MARKER, QiCutAnimatedProperty, QiCutAsset, QiCutAssetKind, QiCutAssetProvenance,
    QiCutBlendMode, QiCutCanvasBoard, QiCutCanvasEdit, QiCutCaptionCue, QiCutClip, QiCutClipSource,
    QiCutClipVisual, QiCutColorAdjust, QiCutColorWheels, QiCutComposition, QiCutCrop, QiCutEffect,
    QiCutKeyframe, QiCutLayer, QiCutLayerContent, QiCutLayerVisual, QiCutProject, QiCutRational,
    QiCutReviewAnnotation, QiCutReviewReply, QiCutSequence, QiCutTextAnimation, QiCutTrack,
    QiCutTrackKind, QiCutTransformAnchor, QiCutWebVttDocument, qicut_caption_cue_id,
    qicut_format_webvtt_document, qicut_parse_webvtt_document, qicut_step_frame_time_us,
};
use qicut_render::{QiCutRenderEngine, QiCutRenderJobOptions, QiCutRenderOptions};
use qicut_render_jobs::{
    QICUT_RENDER_JOB_ACTIVE_LIMIT, QICUT_RENDER_JOB_RETAIN_LIMIT, QICUT_RENDER_PRESET_LIMIT,
    QiCutRenderJobManager, QiCutRenderJobRecovery, QiCutRenderJobRegistration,
    QiCutRenderJobSnapshot, QiCutRenderPreset,
};
use rmcp::{
    ErrorData as McpError, RoleServer, ServerHandler, ServiceExt,
    handler::server::wrapper::{Json, Parameters},
    model::{
        CallToolResult, ContentBlock, Implementation, ListResourceTemplatesResult,
        ListResourcesResult, PaginatedRequestParams, ReadResourceRequestParams,
        ReadResourceResponse, ReadResourceResult, Resource, ResourceContents, ResourceTemplate,
        ServerCapabilities, ServerConfig,
    },
    schemars,
    service::RequestContext,
    tool, tool_handler, tool_router,
    transport::stdio,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

static QICUT_RENDER_JOB_SEQUENCE: AtomicU64 = AtomicU64::new(1);
static QICUT_DESKTOP_PLAYBACK_SEQUENCE: AtomicU64 = AtomicU64::new(1);

#[derive(Clone)]
pub struct QiCutMcpServer {
    store: QiCutProjectStore,
    project_id: String,
    render_jobs: QiCutRenderJobManager,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutProjectInput {
    /// Project ID from project.inspect or the configured project manifest.
    pub project_id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutDesktopPlaybackControlInput {
    /// Project ID from project.inspect or the configured project manifest.
    pub project_id: String,
    /// Optional sequence ID; when provided it must be the sequence selected in the desktop.
    pub sequence_id: Option<String>,
    /// One of `play`, `pause`, or `seek`.
    pub action: String,
    /// Required for `seek` and forbidden for `play`/`pause`; integer microseconds.
    pub time_us: Option<u64>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutCanvasInspectInput {
    pub project_id: String,
    /// Omit to inspect the available board summaries.
    pub board_id: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutCanvasCreateInput {
    pub project_id: String,
    pub expected_revision: u64,
    pub operation_id: String,
    pub board_id: String,
    pub name: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutCanvasDeleteInput {
    pub project_id: String,
    pub expected_revision: u64,
    pub operation_id: String,
    pub board_id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutCanvasEditInput {
    pub project_id: String,
    pub expected_revision: u64,
    pub operation_id: String,
    pub board_id: String,
    /// Atomic board edit batch. Every node, edge, and reference is validated before commit.
    #[schemars(length(min = 1, max = 2000))]
    pub edits: Vec<QiCutCanvasEdit>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutCanvasToTimelineInput {
    pub project_id: String,
    pub expected_revision: u64,
    pub operation_id: String,
    pub board_id: String,
    pub cut_node_id: String,
    pub sequence_id: String,
    pub track_id: String,
    pub start_us: u64,
    /// Duration in microseconds assigned to still images; defaults to three seconds.
    #[serde(default = "qicut_default_canvas_still_duration_us")]
    pub still_duration_us: u64,
}

fn qicut_default_canvas_still_duration_us() -> u64 {
    3_000_000
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutSequenceCreateInput {
    pub project_id: String,
    pub expected_revision: u64,
    pub operation_id: String,
    /// Globally unique sequence ID. Track IDs are derived from this ID.
    pub sequence_id: String,
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub frame_rate: QiCutRational,
    pub audio_sample_rate: u32,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutSequenceUpdateInput {
    pub project_id: String,
    pub expected_revision: u64,
    pub operation_id: String,
    pub sequence_id: String,
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub frame_rate: QiCutRational,
    pub audio_sample_rate: u32,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutSequenceDeleteInput {
    pub project_id: String,
    pub expected_revision: u64,
    pub operation_id: String,
    pub sequence_id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutOpenFilmImportInput {
    pub project_id: String,
    pub expected_revision: u64,
    pub operation_id: String,
    /// The root-level film.html path inside the authorized project directory.
    pub film_relative_path: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutTimelineInput {
    /// Project ID from project.inspect or the configured project manifest.
    pub project_id: String,
    pub sequence_id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutReviewInspectInput {
    pub project_id: String,
    /// Optional sequence filter; omitted reads annotations across all sequences.
    pub sequence_id: Option<String>,
    /// Optional sequence time in integer microseconds; point annotations match at their exact time, while ranges use an exclusive end.
    pub at_us: Option<u64>,
    /// Include resolved notes in the result. Defaults to true.
    #[serde(default = "qicut_default_true")]
    pub include_resolved: bool,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutReviewAnnotationSetInput {
    pub project_id: String,
    pub expected_revision: u64,
    pub operation_id: String,
    /// Complete annotation payload. Reusing an existing ID updates that note.
    pub annotation: QiCutReviewAnnotation,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutReviewAnnotationDeleteInput {
    pub project_id: String,
    pub expected_revision: u64,
    pub operation_id: String,
    pub annotation_id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutReviewReplySetInput {
    pub project_id: String,
    pub expected_revision: u64,
    pub operation_id: String,
    pub annotation_id: String,
    pub reply: QiCutReviewReply,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutReviewReplyDeleteInput {
    pub project_id: String,
    pub expected_revision: u64,
    pub operation_id: String,
    pub annotation_id: String,
    pub reply_id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutHistoryInspectInput {
    /// Project ID from project.inspect.
    pub project_id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutHistoryMutationInput {
    pub project_id: String,
    pub expected_revision: u64,
    pub operation_id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutAssetRegisterInput {
    pub project_id: String,
    pub expected_revision: u64,
    pub operation_id: String,
    pub asset_id: String,
    /// Existing media file under the project directory, using a project-relative path with forward slashes. This does not copy or probe the media.
    pub relative_path: String,
    pub kind: QiCutAssetKind,
    pub duration_us: Option<u64>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutMediaProbeInput {
    /// Project ID returned by project.inspect.
    pub project_id: String,
    /// Existing project-relative media path using forward slashes.
    pub relative_path: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutLocalMediaSearchInput {
    /// Project ID returned by project.inspect; keeps search within the configured QiCut MCP session.
    pub project_id: String,
    /// Absolute local directory explicitly selected by the caller. UNC/network paths are rejected.
    #[schemars(length(min = 1, max = 32768))]
    pub root_path: String,
    /// Case-insensitive terms that must all occur in the relative file path.
    #[schemars(length(max = 256))]
    pub query: String,
    /// Optional media type filter.
    pub kind: Option<QiCutAssetKind>,
    /// Maximum result count from 1 through 100; defaults to 25.
    pub limit: Option<usize>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutBuiltinSoundSearchInput {
    /// Project ID returned by project.inspect.
    pub project_id: String,
    /// Words or phrases in English or Chinese; all whitespace-separated terms must match.
    #[schemars(length(max = 256))]
    pub query: String,
    /// Maximum number of matches, from 1 through 100; defaults to 25.
    pub limit: Option<usize>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutBuiltinSoundTakeInput {
    /// Project ID returned by project.inspect.
    pub project_id: String,
    /// Stable ID returned by media.library_search, such as sounds/whoosh.m4a.
    pub library_asset_id: String,
    /// New project-unique QiCut asset ID.
    pub asset_id: String,
    pub expected_revision: u64,
    pub operation_id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutMediaThumbnailInput {
    /// Project ID returned by project.inspect.
    pub project_id: String,
    /// Registered asset ID returned by project.inspect.
    pub asset_id: String,
    /// Frame time in integer microseconds; image assets use time zero.
    pub time_us: u64,
    /// Maximum thumbnail edge sizes, each between 1 and 4096 pixels.
    pub max_width: u32,
    pub max_height: u32,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutMediaWaveformInput {
    /// Project ID returned by project.inspect.
    pub project_id: String,
    /// Registered audio or video asset ID returned by project.inspect.
    pub asset_id: String,
    /// Start of the source-media window in integer microseconds.
    pub start_us: u64,
    /// End of the source-media window in integer microseconds; the range is limited to 300 seconds.
    pub end_us: u64,
    /// Number of min/max/RMS bins per second, from 1 through 60.
    pub bins_per_second: u32,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutMediaImportInput {
    pub project_id: String,
    pub expected_revision: u64,
    /// Unique asset ID using ASCII letters, digits, '_' or '-'.
    pub asset_id: String,
    /// Absolute path to a local source file. The imported copy is stored under the project's media folder.
    pub source_path: String,
    /// Unique operation key; retries with the same arguments return the original mutation receipt.
    pub operation_id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutMediaLutImportInput {
    pub project_id: String,
    pub expected_revision: u64,
    /// Stable LUT ID using ASCII letters, digits, '_' or '-'.
    pub lut_id: String,
    /// Local .cube file; QiCut copies it into managed project storage after validation.
    pub source_path: String,
    /// Unique operation key; retries with the same arguments return the original mutation receipt.
    pub operation_id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutLutRemoveInput {
    pub project_id: String,
    pub expected_revision: u64,
    pub lut_id: String,
    /// Unique operation key; retries with the same arguments return the original mutation receipt.
    pub operation_id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutAssetRelinkInput {
    pub project_id: String,
    pub expected_revision: u64,
    /// Existing stable asset ID from project.inspect. The replacement must have the same media kind.
    pub asset_id: String,
    /// Absolute path to a local replacement file. The managed copy is added without deleting earlier versions.
    pub source_path: String,
    /// Unique operation key; retries with the same arguments return the original mutation receipt.
    pub operation_id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutPreviewInput {
    pub project_id: String,
    pub expected_revision: u64,
    pub sequence_id: String,
    pub time_us: u64,
    /// Filename written inside the project exports directory; must end in .png.
    pub output_name: String,
    pub overwrite: bool,
}

#[derive(Clone, Copy, Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum QiCutFrameStepDirection {
    Previous,
    Next,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutFrameStepInput {
    pub project_id: String,
    pub expected_revision: u64,
    pub sequence_id: String,
    /// Current sequence time in microseconds. The result advances to the adjacent frame grid time.
    pub at_us: u64,
    pub direction: QiCutFrameStepDirection,
    /// PNG filename written under the project exports directory.
    pub output_name: String,
    pub overwrite: bool,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutRenderInput {
    pub project_id: String,
    pub expected_revision: u64,
    pub sequence_id: String,
    /// Filename written inside the project exports directory; use .mp4 normally or .mov when alpha is true.
    pub output_name: String,
    pub overwrite: bool,
    /// Preserve transparent sequence background in a lossless QTRLE/ARGB QuickTime MOV.
    #[serde(default)]
    pub alpha: bool,
    /// Scale the output width to 3840 pixels while preserving aspect ratio.
    #[serde(default)]
    pub four_k: bool,
    /// Scale output by 0.1–8; when provided, overrides four_k.
    pub scale: Option<f64>,
    /// Inclusive range start in timeline microseconds. Supply this together with to_us.
    pub from_us: Option<u64>,
    /// Exclusive range end in timeline microseconds. Supply this together with from_us.
    pub to_us: Option<u64>,
    /// Apply temporal supersampling to video output. Defaults to 8 samples when enabled.
    #[serde(default)]
    pub motion_blur: bool,
    /// Temporal samples per output frame, from 1 through 64.
    pub samples: Option<u32>,
    /// Exposure as a fraction of one frame, from 0 through 1; defaults to 0.5.
    pub shutter: Option<f64>,
    /// Normalize the final sequence mix to an integrated loudness target from -70 through -5 LUFS.
    pub loudness_lufs: Option<f64>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutAudioLoudnessInput {
    pub project_id: String,
    pub expected_revision: u64,
    pub sequence_id: String,
    /// Inclusive analysis range start in timeline microseconds; supply together with to_us.
    pub from_us: Option<u64>,
    /// Exclusive analysis range end in timeline microseconds; supply together with from_us.
    pub to_us: Option<u64>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutRenderJobInput {
    pub project_id: String,
    pub job_id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutRenderJobListInput {
    pub project_id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutRenderPresetInput {
    pub project_id: String,
    /// Stable lowercase identifier containing letters, digits, hyphens, or underscores.
    pub preset_id: String,
    pub name: String,
    /// Preserve transparent sequence background in a lossless QTRLE/ARGB QuickTime MOV.
    #[serde(default)]
    pub alpha: bool,
    /// Scale output width to 3840 pixels while preserving aspect ratio.
    #[serde(default)]
    pub four_k: bool,
    /// Scale output by 0.1–8; when provided, overrides four_k.
    pub scale: Option<f64>,
    /// Inclusive range start in timeline microseconds. Supply this together with to_us.
    pub from_us: Option<u64>,
    /// Exclusive range end in timeline microseconds. Supply this together with from_us.
    pub to_us: Option<u64>,
    /// Apply temporal supersampling to video output.
    #[serde(default)]
    pub motion_blur: bool,
    /// Temporal samples per output frame, from 1 through 64.
    pub samples: Option<u32>,
    /// Exposure as a fraction of one frame, from 0 through 1.
    pub shutter: Option<f64>,
    /// Normalize the final sequence mix to an integrated loudness target from -70 through -5 LUFS.
    pub loudness_lufs: Option<f64>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutRenderPresetIdInput {
    pub project_id: String,
    pub preset_id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutRenderStartPresetInput {
    pub project_id: String,
    pub expected_revision: u64,
    pub sequence_id: String,
    pub preset_id: String,
    /// Filename written inside the project exports directory; use .mp4 normally or .mov for alpha.
    pub output_name: String,
    pub overwrite: bool,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutRenderBatchItemInput {
    pub preset_id: String,
    /// Filename written inside the project exports directory; extension must match the preset alpha mode.
    pub output_name: String,
    pub overwrite: bool,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutRenderBatchStartInput {
    pub project_id: String,
    pub expected_revision: u64,
    pub sequence_id: String,
    /// Batch contains 1–20 output jobs; each may use a different saved preset.
    pub items: Vec<QiCutRenderBatchItemInput>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutRenderBatchInput {
    pub project_id: String,
    pub batch_id: String,
}

impl QiCutRenderPresetInput {
    fn render_options(&self) -> QiCutRenderOptions {
        QiCutRenderOptions {
            alpha: self.alpha,
            scale: self.scale,
            four_k: self.four_k,
            from_us: self.from_us,
            to_us: self.to_us,
            motion_blur: self.motion_blur,
            samples: self.samples,
            shutter: self.shutter,
            loudness_lufs: self.loudness_lufs,
        }
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutRenderResumeInput {
    pub project_id: String,
    pub job_id: String,
    /// Allow this resumed job to replace its original output if a file now exists there.
    pub overwrite: bool,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutClipAddInput {
    pub project_id: String,
    pub expected_revision: u64,
    /// Unique operation key. Retrying the same key and arguments returns the prior result during this server run.
    pub operation_id: String,
    pub sequence_id: String,
    pub track_id: String,
    pub clip_id: String,
    pub source: QiCutClipSource,
    pub start_us: u64,
    pub source_in_us: u64,
    pub source_out_us: u64,
    pub playback_rate: QiCutRational,
    #[serde(default = "qicut_default_true")]
    pub enabled: bool,
    #[serde(default = "qicut_default_audio_gain")]
    pub audio_gain: f64,
    #[serde(default)]
    pub audio_pan: f64,
    #[serde(default)]
    pub visual: QiCutClipVisual,
}

fn qicut_default_true() -> bool {
    true
}

fn qicut_default_audio_gain() -> f64 {
    1.0
}

fn qicut_render_range_input_is_valid(from_us: Option<u64>, to_us: Option<u64>) -> bool {
    match (from_us, to_us) {
        (None, None) => true,
        (Some(from_us), Some(to_us)) => from_us < to_us,
        _ => false,
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutClipTrimInput {
    pub project_id: String,
    pub expected_revision: u64,
    pub operation_id: String,
    pub clip_id: String,
    pub source_in_us: u64,
    pub source_out_us: u64,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutClipTrimStartInput {
    pub project_id: String,
    pub expected_revision: u64,
    pub operation_id: String,
    pub clip_id: String,
    pub source_in_us: u64,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutClipPlaybackRateInput {
    pub project_id: String,
    pub expected_revision: u64,
    pub operation_id: String,
    pub clip_id: String,
    /// Rational playback rate from 0.1× through 100×, matching OpenFilm.
    pub playback_rate: QiCutRational,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutClipMoveInput {
    pub project_id: String,
    pub expected_revision: u64,
    pub operation_id: String,
    pub clip_id: String,
    pub start_us: u64,
    /// Snap the moving clip's start or end to nearby clip and caption boundaries.
    #[serde(default)]
    pub snap: bool,
    /// Maximum snap distance in microseconds; defaults to 50000 and cannot exceed 1000000.
    pub snap_tolerance_us: Option<u64>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutClipSplitInput {
    pub project_id: String,
    pub expected_revision: u64,
    pub operation_id: String,
    pub clip_id: String,
    pub split_at_us: u64,
    pub right_clip_id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutClipDuplicateInput {
    pub project_id: String,
    pub expected_revision: u64,
    pub operation_id: String,
    pub clip_id: String,
    /// New globally unique clip ID.
    pub duplicate_clip_id: String,
    /// Timeline start for the duplicate, in integer microseconds.
    pub start_us: u64,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutClipDeleteInput {
    pub project_id: String,
    pub expected_revision: u64,
    pub operation_id: String,
    pub clip_id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutTrackStateInput {
    pub project_id: String,
    pub expected_revision: u64,
    pub operation_id: String,
    pub track_id: String,
    pub enabled: Option<bool>,
    pub muted: Option<bool>,
    pub locked: Option<bool>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutTrackCreateInput {
    pub project_id: String,
    pub expected_revision: u64,
    pub operation_id: String,
    pub sequence_id: String,
    pub track_id: String,
    pub name: String,
    pub kind: QiCutTrackKind,
    /// Optional zero-based insert position; omitted means append.
    pub index: Option<usize>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutTrackDeleteInput {
    pub project_id: String,
    pub expected_revision: u64,
    pub operation_id: String,
    pub sequence_id: String,
    pub track_id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutTrackMoveInput {
    pub project_id: String,
    pub expected_revision: u64,
    pub operation_id: String,
    pub sequence_id: String,
    pub track_id: String,
    /// Zero-based destination index in the sequence track list.
    pub destination_index: usize,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutCaptionSetInput {
    pub project_id: String,
    pub expected_revision: u64,
    pub operation_id: String,
    pub sequence_id: String,
    pub track_id: String,
    pub cue: QiCutCaptionCue,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutCaptionDeleteInput {
    pub project_id: String,
    pub expected_revision: u64,
    pub operation_id: String,
    pub sequence_id: String,
    pub track_id: String,
    pub caption_id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutCaptionStylesSetInput {
    pub project_id: String,
    pub expected_revision: u64,
    pub operation_id: String,
    pub sequence_id: String,
    pub track_id: String,
    /// Raw CSS contents of WebVTT STYLE blocks; these are parsed by QiCut's native ASS mapping.
    pub styles: Vec<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutCaptionImportInput {
    pub project_id: String,
    pub expected_revision: u64,
    pub operation_id: String,
    pub sequence_id: String,
    pub track_id: String,
    /// WebVTT text. Filesystem paths are not accepted by this tool.
    pub webvtt: String,
    /// Optional language metadata from the OpenFilm `<track srclang>` attribute.
    #[serde(default)]
    pub language: Option<String>,
    /// Optional display label metadata from the OpenFilm `<track label>` attribute.
    #[serde(default)]
    pub label: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutCaptionExportInput {
    pub project_id: String,
    pub sequence_id: String,
    pub track_id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutClipVisualInput {
    pub project_id: String,
    pub expected_revision: u64,
    pub operation_id: String,
    pub clip_id: String,
    pub visual: QiCutClipVisual,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutClipCropInput {
    pub project_id: String,
    pub expected_revision: u64,
    pub operation_id: String,
    pub clip_id: String,
    pub crop: QiCutCrop,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutClipAnchorInput {
    pub project_id: String,
    pub expected_revision: u64,
    pub operation_id: String,
    pub clip_id: String,
    pub anchor: QiCutTransformAnchor,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutClipBlendModeInput {
    pub project_id: String,
    pub expected_revision: u64,
    pub operation_id: String,
    pub clip_id: String,
    pub blend_mode: QiCutBlendMode,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutClipEffectsSetInput {
    pub project_id: String,
    pub expected_revision: u64,
    pub operation_id: String,
    pub clip_id: String,
    /// Ordered typed effect stack. An empty list clears all effects.
    pub effects: Vec<QiCutEffect>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutClipColorAdjustSetInput {
    pub project_id: String,
    pub expected_revision: u64,
    pub operation_id: String,
    pub clip_id: String,
    /// Replace all seven basic adjustments; zero is neutral. Ranges mirror OpenFilm's inspector.
    pub color_adjust: QiCutColorAdjust,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutClipColorWheelsSetInput {
    pub project_id: String,
    pub expected_revision: u64,
    pub operation_id: String,
    pub clip_id: String,
    /// Replace the OpenFilm-style shadows, midtones, and highlights RGB/master gains.
    pub color_wheels: QiCutColorWheels,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutClipColorAdjustCopyInput {
    pub project_id: String,
    pub expected_revision: u64,
    pub operation_id: String,
    pub source_clip_id: String,
    /// Replace the basic adjustment on these targets; at most 1024, without duplicates.
    #[schemars(length(max = 1024))]
    pub target_clip_ids: Vec<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutClipKeyframesSetInput {
    pub project_id: String,
    pub expected_revision: u64,
    pub operation_id: String,
    pub clip_id: String,
    pub property: QiCutAnimatedProperty,
    pub keyframes: Vec<QiCutKeyframe>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutClipStateInput {
    pub project_id: String,
    pub expected_revision: u64,
    pub operation_id: String,
    pub clip_id: String,
    pub enabled: Option<bool>,
    pub audio_gain: Option<f64>,
    pub audio_pan: Option<f64>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutClipAudioFadesInput {
    pub project_id: String,
    pub expected_revision: u64,
    pub operation_id: String,
    pub clip_id: String,
    /// Fade-in duration on the timeline after playback-rate conversion.
    pub fade_in_us: Option<u64>,
    /// Fade-out duration on the timeline after playback-rate conversion.
    pub fade_out_us: Option<u64>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutClipVisualFadesInput {
    pub project_id: String,
    pub expected_revision: u64,
    pub operation_id: String,
    pub clip_id: String,
    /// Picture opacity fade-in duration on the timeline after playback-rate conversion.
    pub fade_in_us: Option<u64>,
    /// Picture opacity fade-out duration on the timeline after playback-rate conversion.
    pub fade_out_us: Option<u64>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutCompositionCreateInput {
    pub project_id: String,
    pub expected_revision: u64,
    pub operation_id: String,
    pub composition_id: String,
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub duration_us: u64,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutCompositionDeleteInput {
    pub project_id: String,
    pub expected_revision: u64,
    pub operation_id: String,
    pub composition_id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutLayerAddInput {
    pub project_id: String,
    pub expected_revision: u64,
    pub operation_id: String,
    pub composition_id: String,
    pub layer: QiCutLayer,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutLayerDeleteInput {
    pub project_id: String,
    pub expected_revision: u64,
    pub operation_id: String,
    pub composition_id: String,
    pub layer_id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutLayerVisualInput {
    pub project_id: String,
    pub expected_revision: u64,
    pub operation_id: String,
    pub layer_id: String,
    pub visual: QiCutLayerVisual,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutLayerCropInput {
    pub project_id: String,
    pub expected_revision: u64,
    pub operation_id: String,
    pub layer_id: String,
    pub crop: QiCutCrop,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutLayerAnchorInput {
    pub project_id: String,
    pub expected_revision: u64,
    pub operation_id: String,
    pub layer_id: String,
    pub anchor: QiCutTransformAnchor,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutLayerBlendModeInput {
    pub project_id: String,
    pub expected_revision: u64,
    pub operation_id: String,
    pub layer_id: String,
    pub blend_mode: QiCutBlendMode,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutLayerContentInput {
    pub project_id: String,
    pub expected_revision: u64,
    pub operation_id: String,
    pub layer_id: String,
    pub content: QiCutLayerContent,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutKeyframesSetInput {
    pub project_id: String,
    pub expected_revision: u64,
    pub operation_id: String,
    pub composition_id: String,
    pub layer_id: String,
    pub property: QiCutAnimatedProperty,
    pub keyframes: Vec<QiCutKeyframe>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutTextAnimationSetInput {
    pub project_id: String,
    pub expected_revision: u64,
    pub operation_id: String,
    pub layer_id: String,
    pub animation: QiCutTextAnimation,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutTextAnimationClearInput {
    pub project_id: String,
    pub expected_revision: u64,
    pub operation_id: String,
    pub layer_id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutAnimationSampleInput {
    pub project_id: String,
    pub composition_id: String,
    pub layer_id: String,
    pub property: QiCutAnimatedProperty,
    /// Composition-local sample time in integer microseconds.
    pub time_us: u64,
}

#[derive(Clone, Debug, Serialize, JsonSchema)]
pub struct QiCutToolResponse {
    pub ok: bool,
    pub data: Option<Value>,
    pub error: Option<QiCutToolError>,
}

#[derive(Clone, Debug, Serialize, JsonSchema)]
pub struct QiCutToolError {
    pub code: String,
    pub message: String,
}

fn qicut_unix_time_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
}

fn qicut_new_render_job_id() -> String {
    let sequence = QICUT_RENDER_JOB_SEQUENCE.fetch_add(1, Ordering::Relaxed);
    format!("render_{:x}_{sequence:x}", qicut_unix_time_ms())
}

fn qicut_render_batch_value(batch_id: &str, jobs: Vec<QiCutRenderJobSnapshot>) -> Value {
    let total = jobs.len();
    let count_status = |status: &str| jobs.iter().filter(|job| job.status == status).count();
    let queued = count_status("queued");
    let rendering = count_status("rendering");
    let succeeded = count_status("succeeded");
    let failed = count_status("failed");
    let cancelled = count_status("cancelled");
    let interrupted = count_status("interrupted");
    let progress_percent = if total == 0 {
        0
    } else {
        (jobs
            .iter()
            .map(|job| u32::from(job.progress_percent))
            .sum::<u32>()
            / total as u32) as u8
    };
    let status = if total == 0 {
        "empty"
    } else if succeeded == total {
        "succeeded"
    } else if cancelled == total {
        "cancelled"
    } else if interrupted == total {
        "interrupted"
    } else if cancelled > 0 && failed == 0 && interrupted == 0 && queued + rendering == 0 {
        "cancelled"
    } else if interrupted > 0 && failed == 0 && queued + rendering == 0 {
        "interrupted"
    } else if queued + rendering > 0 {
        if rendering > 0 { "rendering" } else { "queued" }
    } else {
        "completed_with_errors"
    };
    json!({
        "batch_id": batch_id,
        "status": status,
        "progress_percent": progress_percent,
        "total": total,
        "queued": queued,
        "rendering": rendering,
        "succeeded": succeeded,
        "failed": failed,
        "cancelled": cancelled,
        "interrupted": interrupted,
        "jobs": jobs,
    })
}

fn qicut_spawn_render_task(
    jobs: QiCutRenderJobManager,
    store: QiCutProjectStore,
    job_id: String,
    recovery: QiCutRenderJobRecovery,
    progress: Arc<AtomicU8>,
) -> Result<(), &'static str> {
    let task_job_id = job_id.clone();
    let task_jobs = jobs.clone();
    let scheduler_jobs = jobs.clone();
    let scheduler_store = store.clone();
    let engine = QiCutRenderEngine::from_environment();
    let task = tokio::spawn(async move {
        let permit = match task_jobs.acquire_render_slot().await {
            Ok(permit) => permit,
            Err(code) => {
                task_jobs.finish(&task_job_id, Err(code.to_owned()));
                let _ = qicut_schedule_render_tasks(scheduler_jobs, scheduler_store);
                return;
            }
        };
        let result = engine
            .export_sequence_with_options_and_progress(
                &store,
                &recovery.project,
                &recovery.sequence_id,
                &recovery.output_relative_path,
                recovery.overwrite,
                QiCutRenderJobOptions {
                    render: recovery.render,
                    progress: progress.clone(),
                },
            )
            .await
            .map_err(|error| error.to_string());
        drop(permit);
        task_jobs.finish(&task_job_id, result);
        let _ = qicut_schedule_render_tasks(scheduler_jobs, scheduler_store);
    });
    jobs.attach_task(&job_id, task)
}

fn qicut_schedule_render_tasks(
    jobs: QiCutRenderJobManager,
    store: QiCutProjectStore,
) -> Result<(), &'static str> {
    loop {
        let launches = jobs.claim_queued()?;
        if launches.is_empty() {
            return Ok(());
        }
        let mut launch_failed = false;
        for (job_id, recovery, progress) in launches {
            if qicut_spawn_render_task(
                jobs.clone(),
                store.clone(),
                job_id.clone(),
                recovery,
                progress,
            )
            .is_err()
            {
                jobs.finish(
                    &job_id,
                    Err("render task could not be attached to the job manager".to_owned()),
                );
                launch_failed = true;
            }
        }
        if !launch_failed {
            return Ok(());
        }
    }
}

impl QiCutMcpServer {
    pub fn new(store: QiCutProjectStore, project: &QiCutProject) -> Result<Self, String> {
        let project_root = store
            .manifest_path()
            .parent()
            .ok_or_else(|| "QiCut project manifest has no parent directory".to_owned())?
            .to_path_buf();
        let render_jobs = QiCutRenderJobManager::open(project_root, &project.project_id)?;
        Ok(Self {
            store,
            project_id: project.project_id.clone(),
            render_jobs,
        })
    }

    fn project_for(&self, requested_id: &str) -> Result<QiCutProject, String> {
        if requested_id != self.project_id {
            return Err(
                "project_id does not match the project authorized for this MCP process".to_owned(),
            );
        }
        self.store.snapshot().map_err(|error| error.to_string())
    }

    fn desktop_context_snapshot(&self, requested_id: &str) -> Result<Value, (String, String)> {
        let project = self
            .project_for(requested_id)
            .map_err(|message| ("PROJECT_ACCESS_ERROR".to_owned(), message))?;
        let manifest_path = self.store.manifest_path();
        let project_root = manifest_path.parent().ok_or_else(|| {
            (
                "PROJECT_PATH_ERROR".to_owned(),
                "project manifest has no parent directory".to_owned(),
            )
        })?;
        let context_path = project_root.join(QICUT_DESKTOP_CONTEXT_FILE_NAME);
        let metadata = match fs::symlink_metadata(&context_path) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(json!({
                    "available": false,
                    "reason": "desktop_context_not_published"
                }));
            }
            Err(error) => return Err(("CONTEXT_READ_ERROR".to_owned(), error.to_string())),
        };
        if !metadata.is_file() || metadata.file_type().is_symlink() || metadata.len() > 65_536 {
            return Err((
                "CONTEXT_FILE_INVALID".to_owned(),
                "desktop context must be a regular project-local file no larger than 64 KiB"
                    .to_owned(),
            ));
        }
        let canonical_context = fs::canonicalize(&context_path)
            .map_err(|error| ("CONTEXT_READ_ERROR".to_owned(), error.to_string()))?;
        if !canonical_context.starts_with(project_root) {
            return Err((
                "CONTEXT_FILE_INVALID".to_owned(),
                "desktop context resolves outside the project directory".to_owned(),
            ));
        }
        let bytes = fs::read(canonical_context)
            .map_err(|error| ("CONTEXT_READ_ERROR".to_owned(), error.to_string()))?;
        let context: Value = serde_json::from_slice(&bytes)
            .map_err(|error| ("CONTEXT_FILE_INVALID".to_owned(), error.to_string()))?;
        if context.get("product").and_then(Value::as_str) != Some("QiCut")
            || context.get("schema_version").and_then(Value::as_u64) != Some(1)
            || context.get("project_id").and_then(Value::as_str)
                != Some(project.project_id.as_str())
        {
            return Ok(json!({
                "available": false,
                "reason": "desktop_context_project_mismatch"
            }));
        }
        let Some(updated_at_ms) = context
            .get("updated_at_unix_ms")
            .and_then(Value::as_u64)
            .map(u128::from)
        else {
            return Err((
                "CONTEXT_FILE_INVALID".to_owned(),
                "desktop context has no valid update timestamp".to_owned(),
            ));
        };
        let now_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis();
        let age_ms = now_ms.saturating_sub(updated_at_ms);
        Ok(json!({
            "available": true,
            "fresh": age_ms <= 3_000,
            "age_ms": age_ms,
            "project_revision_matches": context
                .get("project_revision")
                .and_then(Value::as_u64)
                == Some(project.revision),
            "context": context
        }))
    }

    fn response_ok(data: impl Serialize) -> Json<QiCutToolResponse> {
        match serde_json::to_value(data) {
            Ok(data) => Json(QiCutToolResponse {
                ok: true,
                data: Some(data),
                error: None,
            }),
            Err(error) => Self::response_error("SERIALIZATION_ERROR", error.to_string()),
        }
    }

    fn response_error(
        code: impl Into<String>,
        message: impl Into<String>,
    ) -> Json<QiCutToolResponse> {
        Json(QiCutToolResponse {
            ok: false,
            data: None,
            error: Some(QiCutToolError {
                code: code.into(),
                message: message.into(),
            }),
        })
    }
}

#[tool_router]
impl QiCutMcpServer {
    #[tool(
        name = "engine.capabilities",
        description = "List implemented QiCut editing and animation capabilities. Use this before proposing an operation the project may not support."
    )]
    fn engine_capabilities(&self) -> Json<QiCutToolResponse> {
        Self::response_ok(json!({
            "product": QICUT_PRODUCT_MARKER,
            "project_format": "qicut.project",
            "schema_version": 1,
            "browser_runtime": false,
            "native_desktop_playback": {
                "available": true,
                "audio": "streamed stereo 48 kHz PCM through WinMM; uses the shared QiCut export true-peak limiter",
                "clock": "waveOut device sample position",
                "video": "FFmpeg frame samples follow the audio clock and may lag under heavy render load",
                "controls": "native Play/Pause and Space key; desktop.playback_control exposes play, pause, and seek over authenticated loopback IPC while the desktop context heartbeat is fresh"
            },
            "read_only_resources": {
                "system_prompt": "qicut://guides/system-prompt",
                "skill_index": "qicut://skills/index",
                "skill": "qicut://skills/{name}",
                "project_summary": "qicut://projects/{project_id}/summary",
                "desktop_selection_context": "qicut://projects/{project_id}/desktop-context",
                "sequence_timeline": "qicut://projects/{project_id}/sequences/{sequence_id}/timeline",
                "review_annotations": "qicut://projects/{project_id}/review",
                "composition": "qicut://projects/{project_id}/compositions/{composition_id}",
                "canvas_board": "qicut://projects/{project_id}/canvases/{board_id}",
                "render_job_template": "qicut://jobs/{job_id}"
            },
            "available": [
                "project.inspect",
                "desktop.selection_context",
                "project.validate",
                "canvas.inspect",
                "canvas.create",
                "canvas.delete",
                "canvas.edit",
                "canvas.to_timeline",
                "sequence.create",
                "sequence.update",
                "sequence.delete",
                "project.import_openfilm",
                "timeline.inspect",
                "review.inspect",
                "review.annotation.set",
                "review.annotation.delete",
                "review.reply.set",
                "review.reply.delete",
                "media.probe",
                "media.search_local",
                "media.library_search",
                "media.library_take",
                "media.thumbnail",
                "media.waveform",
                "audio.loudness_analysis",
                "media.import",
                "media.lut_import",
                "lut.remove",
                "asset.relink",
                "asset.register",
                "clip.add",
                "clip.trim",
                "clip.trim_start",
                "clip.set_playback_rate",
                "clip.move",
                "timeline.clip_edge_snapping",
                "clip.split",
                "clip.delete",
                "clip.duplicate",
                "clip.set_state",
                "clip.set_audio_fades",
                "clip.set_visual_fades",
                "clip.set_visual",
                "clip.set_blend_mode",
                "clip.set_effects",
                "clip.set_color_adjust",
                "clip.set_color_wheels",
                "clip.copy_color_adjust",
                "clip.set_keyframes",
                "track.set_state",
                "track.create",
                "track.delete",
                "track.move",
                "caption.set",
                "caption.set_styles",
                "caption.delete",
                "caption.import_vtt",
                "caption.export_vtt",
                "history.inspect",
                "history.undo",
                "history.redo",
                "composition.create",
                "composition.delete",
                "layer.add",
                "layer.delete",
                "layer.set_visual",
                "layer.set_blend_mode",
                "layer.set_content",
                "animation.set_keyframes",
                "animation.set_text_split",
                "animation.clear_text_split",
                "animation.inspect",
                "animation.sample",
                "preview.render_frame",
                "preview.step_frame",
                "desktop.playback_control",
                "render.export",
                "render.preset.create",
                "render.preset.list",
                "render.preset.update",
                "render.preset.delete",
                "render.start",
                "render.start_preset",
                "render.batch.start",
                "render.batch.get",
                "render.batch.cancel",
                "render.list",
                "render.get",
                "render.resume",
                "render.cancel"
            ],
            "not_yet_available": [
                "continuous_video_decode",
                "review.native_workbench",
                "review.region_capture_ui",
                "canvas.native_board_ui",
                "canvas.ai_generation_provider",
                "color.grading_workbench",
                "clip.masks",
                "clip.blend_modes_non_separable",
                "caption.visual_style_editor",
                "caption.word_timing",
                "caption.translation",
                "timeline.groups",
                "timeline.grid_and_global_snap_guides",
                "media.proxy_generation",
                "media.provider_search_and_generation",
                "plugin.sdk",
                "desktop.ai_workspace",
                "openfilm.arbitrary_html_script_webgl_execution",
                "project.nle_interchange"
            ],
            "editing_history": {
                "undo_redo_snapshot_limit": 100,
                "durable": true,
                "receipt_limit": 10000,
                "storage": "QiCut-History.json with QiCut-Transaction.json write-ahead recovery"
            },
            "project_writer_lock": {
                "exclusive_per_mutation": true,
                "cross_process_open": true,
                "storage": "QiCut-Project.lock",
                "stale_client_behavior": "snapshots refresh from disk; expected_revision rejects stale edits"
            },
            "render_jobs": {
                "active_limit": QICUT_RENDER_JOB_ACTIVE_LIMIT,
                "retained_job_limit": QICUT_RENDER_JOB_RETAIN_LIMIT,
                "queue_limit": QICUT_RENDER_JOB_RETAIN_LIMIT,
                "one_manager_per_project": true,
                "lifecycle": "durable_project_journal",
                "storage": "QiCut-Render-Jobs.json",
                "batch_limit_per_request": 20,
                "batch_registration": "all_outputs_validate_and_journal_atomically_before_any_render_starts",
                "scheduling": "FIFO_async_queue_with_two_shared_render_slots;synchronous_render.export_acquires_the_same_capacity;completed_jobs_release_capacity_for_the_next_queued_job",
                "restart_behavior": "queued_or_rendering_jobs_become_interrupted_and_can_be_retried_from_the_pinned_project_snapshot",
                "resume_behavior": "reruns_the_saved_export_from_the_beginning_without_an_FFmpeg_frame_checkpoint"
            },
            "render_presets": {
                "limit": QICUT_RENDER_PRESET_LIMIT,
                "storage": "QiCut-Render-Jobs.json",
                "scope": "project",
                "start_behavior": "render.start_preset uses the saved preset options exactly; output filename and overwrite are supplied per job"
            },
            "render": {
                "video_export": "MP4, H.264 video, AAC audio",
                "alpha_export": "MOV, lossless QTRLE video with ARGB alpha, AAC audio; set alpha=true and use an .mov output_name",
                "resolution_scaling": "Set four_k=true for 3840 px output width, or scale to a factor from 0.1 to 8; explicit scale takes precedence",
                "range_export": "Set from_us and to_us together to export the timeline interval [from_us, to_us); both are integer microseconds and to_us must not exceed sequence duration",
                "motion_blur": "Set motion_blur=true or samples>1 for temporal supersampling; samples may be 1 through 64 (default 8 when motion_blur is enabled), shutter is a 0..1 fraction of one frame (default 0.5)",
                "motion_blur_pipeline": "Every centered temporal sample uses the shared timeline graph and is frame-aligned before linear accumulation; transparent output uses premultiplied alpha, audio remains at the sequence sample rate, and output metadata reports the effective sample count and shutter",
                "loudness_analysis": "audio.loudness_analysis measures a sequence mix or bounded timeline range with FFmpeg EBU R128 integrated loudness, loudness range, and true peak",
                "loudness_normalization": "Set loudness_lufs from -70 through -5 on render.export or render.start; FFmpeg loudnorm normalizes the final audio mix, and the result reports before/after measurements and target status",
                "frame_preview": "PNG image content returned to the caller",
                "supported_media": ["video", "image", "audio"],
                "supported_audio_clip_controls": {
                    "gain": "clip.add.audio_gain and clip.set_state.audio_gain; linear multiplier",
                    "pan": "clip.add.audio_pan and clip.set_state.audio_pan; -1 is left, 0 is center, 1 is right"
                },
                "supported_clip_visuals": ["position", "size", "rotation", "rotation_anchor", "opacity", "object_fit", "rectangular_crop_inset"],
                "supported_layer_visuals": ["position", "size", "rotation", "rotation_anchor", "opacity", "object_fit", "rectangular_crop_inset"],
                "supported_transform_keyframes": ["position", "scale", "anchor", "rotation_deg", "opacity"],
                "supported_filter_keyframes": ["filter_brightness", "filter_contrast", "filter_saturation", "filter_hue_deg", "filter_grayscale", "filter_invert", "filter_blur_px", "filter_glow_px"],
                "openfilm_css_keyframes": {
                    "supported_properties": ["translate", "scale", "rotate", "opacity", "--fx-ax/--fx-ay", "--fx-brightness", "--fx-contrast", "--fx-saturate", "--fx-hue", "--fx-grayscale", "--fx-invert", "--fx-blur (0..64 px)", "--fx-glow (0..64 px)"],
                    "supported_timing": ["linear", "ease", "ease-in", "ease-out", "ease-in-out", "bounded cubic-bezier(x1,y1,x2,y2)"],
                    "supported_delay": ["zero", "calc(var(--clip-length) - time)"],
                    "constraints": "single-iteration normal running animations; filter custom properties animate only when the matching filter() references var(--fx-name); multiple comma-separated shorthands are accepted only when their converted visual properties do not conflict; missing 0% or 100% values inherit the static clip baseline; delayed animations require both fill, and animations ending before the media clip require forwards or both; steps, alternate/reverse, backwards-only fill, and unsupported properties produce migration diagnostics; blur and glow (0..64 px) are sampled at the render frame rate with FFmpeg runtime filter commands and share a one-million-command budget across each clip or composition render graph, including motion-blur branches"
                },
                "openfilm_clip_overrides": {
                    "supported": ["clip-level picture opacity fade-in/out from overrides[{fade:[in,out]}] on visual clips", "clip-level audio fade-in/out from overrides[{fade:[in,out]}] on audio/video clips"],
                    "fade_time_unit": "seconds rounded to milliseconds then stored as integer microseconds",
                    "page_selectors": "For local static HTML iframe clips, simple tag, #id, and .class selectors support style, text, translate t, scale s, rotate r, and native text split presets; complex selectors and unsupported fields are diagnosed",
                    "diagnostics": "Unsupported page layout, selector, style, and clip override fields are reported individually"
                },
                "openfilm_static_pages": {
                    "supported": ["local .html/.htm iframe source with #t=in,out or a literal window.film.duration", "statically positioned absolute/fixed text and solid-color shape layers", "local img assets", "literal window.film width/height and meta viewport dimensions", "static opacity, rotation, object-fit, clip-path inset crop, 17 blend modes, and --fx-ax/--fx-ay anchors", "embedded CSS selector rules and supported single-iteration visual keyframes", "simple page selector overrides for style, text, t, s, r, and supported text split presets"],
                    "constraints": "No browser or script runtime; a page without a statically readable duration needs #t=in,out; viewport uses literal window.film dimensions, meta viewport, or sequence size; nodes need explicit pixel left/top/width/height; non-zero nested containing blocks, external stylesheets, nested iframes, canvas, SVG, video/audio elements, responsive layout, and unsupported CSS receive migration diagnostics"
                },
                "supported_static_css_filters": ["blur", "drop-shadow", "brightness", "contrast", "saturate", "hue-rotate", "grayscale", "invert"],
                "css_glow": "Static centered white drop-shadow using the OpenFilm 85% alpha; render bounds expand by four times sigma on each side and remain within 16384 px",
                "supported_clip_blend_modes": ["normal", "multiply", "screen", "overlay", "darken", "lighten", "plus-lighter", "color-dodge", "color-burn", "soft-light", "hard-light", "difference", "exclusion", "hue", "saturation", "color", "luminosity"],
                "supported_layer_blend_modes": ["normal", "multiply", "screen", "overlay", "darken", "lighten", "plus-lighter", "color-dodge", "color-burn", "soft-light", "hard-light", "difference", "exclusion", "hue", "saturation", "color", "luminosity"],
                "blend_mode_pipeline": "All 17 OpenFilm CSS blend modes are stored on clips and composition layers; separable modes use alpha-aware source-over compositing and non-separable HSL modes use the CSS Lum/Sat/SetLum/SetSat compositor in the shared FFmpeg graph",
                "supported_clip_effects": ["brightness", "contrast", "saturation", "gamma", "hue", "box_blur", "gaussian_blur", "css_glow", "filter_brightness", "filter_contrast", "filter_saturation", "filter_grayscale", "filter_invert", "rgb_curves", "hue_curves", "lut_3d"],
                "supported_clip_color_wheels": ["shadows", "midtones", "highlights"],
                "clip_color_wheel_parameters": {
                    "channels": ["red", "green", "blue", "master"],
                    "neutral": 1.0,
                    "shadows_and_highlights": [0.2, 1.8],
                    "midtones": [0.1, 1.9],
                    "maximum_unique_grades_per_render": 128,
                    "rendering": "OpenFilm GradingTone ACEScct tone-curve port sampled to a 4096-entry 1D LUT after sRGB-to-ACEScct conversion and before ACEScct-to-sRGB conversion; shared preview/export SDR path, not the full OCIO-managed color pipeline"
                },
                "rgb_curves": {
                    "channels": ["master", "red", "green", "blue"],
                    "control_points": {"minimum": 2, "maximum": 32, "coordinate_range": [0.0, 1.0], "x_order": "strictly_increasing_with_float32_midpoint_room", "y_order": "nondecreasing", "x_endpoints": [0.0, 1.0]},
                    "maximum_unique_stacks_per_render": 128,
                    "rendering": "OpenFilm monotone RGB spline fit sampled to a 4096-entry 1D LUT; applied in QiCut's SDR video pipeline, not colorimetrically identical to ACEScct/OCIO"
                },
                "hue_curves": {
                    "channels": ["hue_hue", "hue_sat", "hue_lum", "lum_sat", "sat_sat", "lum_lum", "sat_lum", "hue_fx"],
                    "openfilm_adjust_channels": ["hue_hue", "hue_sat", "hue_lum", "lum_sat", "sat_sat"],
                    "control_points": {"minimum_per_channel": 2, "maximum_per_channel": 32, "maximum_total": 56, "x_range": [0.0, 1.0], "x_order": "strictly_increasing", "gain_y_range": [0.0, 4.0], "hue_fx_y_range": [-1.0, 1.0], "diagonal_channels": "nondecreasing_y"},
                    "maximum_unique_stacks_per_render": 16,
                    "rendering": "OpenFilm OpenColorIO hue spline fitting and log-style HSY grading in ACEScct, sampled into a 33-cubed 3D LUT in QiCut's SDR preview/export graph"
                },
                "supported_clip_color_adjustments": ["temperature", "tint", "exposure", "contrast", "highlights", "shadows", "saturation"],
                "clip_color_adjustment_parameter_ranges": {
                    "temperature": [-100.0, 100.0],
                    "tint": [-100.0, 100.0],
                    "exposure_stops": [-4.0, 4.0],
                    "contrast": [-100.0, 100.0],
                    "highlights": [-100.0, 100.0],
                    "shadows": [-100.0, 100.0],
                    "saturation": [-100.0, 100.0]
                },
                "clip_color_adjustment_pipeline": "shared preview/export FFmpeg SDR approximation; not yet colorimetrically equivalent to OpenFilm ACEScct/OCIO",
                "effect_parameter_ranges": {
                    "brightness": [-1.0, 1.0],
                    "contrast": [0.0, 4.0],
                    "saturation": [0.0, 3.0],
                    "gamma": [0.1, 10.0],
                    "hue_degrees": [-360.0, 360.0],
                    "box_blur_radius_px": [0.0, 64.0],
                    "gaussian_blur_sigma_px": [0.0, 64.0],
                    "css_glow_sigma_px": [0.0, 64.0],
                    "filter_brightness_factor": [0.0, 4.0],
                    "filter_contrast_factor": [0.0, 4.0],
                    "filter_saturation_factor": [0.0, 3.0],
                    "filter_grayscale_amount": [0.0, 1.0],
                    "filter_invert_amount": [0.0, 1.0]
                },
                "animated_clip_properties": ["position", "scale", "anchor", "rotation_deg", "opacity", "filter_brightness", "filter_contrast", "filter_saturation", "filter_hue_deg", "filter_grayscale", "filter_invert", "filter_blur_px", "filter_glow_px"],
                "audio_clip_properties": ["gain", "fade_in", "fade_out"],
                "caption_tracks": "WebVTT cue import, editing, and export with preserved cue placement settings; preview/export requires an FFmpeg build with the libass subtitles filter",
                "preserved_caption_settings": ["line", "position", "size", "align", "vertical", "region"],
                "supported_composition_layers": ["text", "rectangle", "ellipse", "line", "image", "video", "nested_composition"],
                "animated_composition_properties": ["position", "scale", "anchor", "rotation_deg", "opacity", "filter_brightness", "filter_contrast", "filter_saturation", "filter_hue_deg", "filter_grayscale", "filter_invert", "filter_blur_px", "filter_glow_px", "text"],
                "text_split_animation": {
                    "available": true,
                    "tool": "animation.set_text_split",
                    "presets": ["fade", "rise", "pop", "blur", "typewriter", "drop"],
                    "preset_default_duration_us": {
                        "fade": 500000,
                        "rise": 500000,
                        "pop": 450000,
                        "blur": 600000,
                        "typewriter": 10000,
                        "drop": 500000
                    },
                    "default_stagger_us": 40000,
                    "typewriter_default_stagger_us": 60000,
                    "split_modes": ["character", "word", "line"],
                    "orders": ["forward", "reverse", "center", "random"],
                    "directions": ["in", "out"],
                    "unit_limit": 2048,
                    "random_order": "OpenFilm-compatible count-seeded deterministic shuffle",
                    "whitespace": "preserved statically between animated units",
                    "clock": "composition-local integer microseconds"
                },
                "limitations": [
                    "basic_clip_effects_and_cube_luts_only",
                    "only_3d_cube_luts_are_supported;_ocio_cdl_and_clf_are_not_supported",
                    "color_adjustments_use_an_sdr_approximation_not_openfilm_acescct_ocio",
                    "no_gpu_acceleration",
                    "caption_css_styles_and_region_definitions_not_modeled"
                ]
            },
            "asset_kinds": [QiCutAssetKind::Video, QiCutAssetKind::Audio, QiCutAssetKind::Image],
            "time_unit": "integer microseconds",
            "rates": "positive rational numerator/denominator"
        }))
    }

    #[tool(
        name = "history.inspect",
        description = "Read whether this project can undo or redo, and the retained durable edit depths."
    )]
    fn history_inspect(
        &self,
        Parameters(input): Parameters<QiCutHistoryInspectInput>,
    ) -> Json<QiCutToolResponse> {
        if let Err(message) = self.project_for(&input.project_id) {
            return Self::response_error("PROJECT_ACCESS_ERROR", message);
        }
        match self.store.history_state() {
            Ok(history) => Self::response_ok(history),
            Err(error) => Self::response_error(error.code(), error.to_string()),
        }
    }

    #[tool(
        name = "history.undo",
        description = "Undo the most recent project edit. The operation is revision-checked and the restored project and durable history are journaled before commit. Up to 100 undo/redo snapshots persist across restarts."
    )]
    async fn history_undo(
        &self,
        Parameters(input): Parameters<QiCutHistoryMutationInput>,
    ) -> Json<QiCutToolResponse> {
        if let Err(message) = self.project_for(&input.project_id) {
            return Self::response_error("PROJECT_ACCESS_ERROR", message);
        }
        let store = self.store.clone();
        match tokio::task::spawn_blocking(move || {
            store.apply(
                &input.operation_id,
                input.expected_revision,
                QiCutEditCommand::Undo,
            )
        })
        .await
        {
            Ok(Ok(result)) => Self::response_ok(result),
            Ok(Err(error)) => Self::response_error(error.code(), error.to_string()),
            Err(error) => Self::response_error("INTERNAL", error.to_string()),
        }
    }

    #[tool(
        name = "history.redo",
        description = "Redo the most recently undone project edit. The operation is revision-checked and the restored project and durable history are journaled before commit. Up to 100 undo/redo snapshots persist across restarts."
    )]
    async fn history_redo(
        &self,
        Parameters(input): Parameters<QiCutHistoryMutationInput>,
    ) -> Json<QiCutToolResponse> {
        if let Err(message) = self.project_for(&input.project_id) {
            return Self::response_error("PROJECT_ACCESS_ERROR", message);
        }
        let store = self.store.clone();
        match tokio::task::spawn_blocking(move || {
            store.apply(
                &input.operation_id,
                input.expected_revision,
                QiCutEditCommand::Redo,
            )
        })
        .await
        {
            Ok(Ok(result)) => Self::response_ok(result),
            Ok(Err(error)) => Self::response_error(error.code(), error.to_string()),
            Err(error) => Self::response_error("INTERNAL", error.to_string()),
        }
    }

    #[tool(
        name = "project.inspect",
        description = "Read the configured QiCut project summary and revision. This tool does not modify the project."
    )]
    fn project_inspect(
        &self,
        Parameters(input): Parameters<QiCutProjectInput>,
    ) -> Json<QiCutToolResponse> {
        match self.project_for(&input.project_id) {
            Ok(project) => Self::response_ok(json!({
                "project_id": project.project_id,
                "name": project.name,
                "revision": project.revision,
                "sequence_count": project.sequences.len(),
                "asset_count": project.assets.len(),
                "lut_count": project.luts.len(),
                "luts": &project.luts,
                "composition_count": project.compositions.len(),
                "canvas_count": project.canvases.len(),
                "review_annotation_count": project.review_annotations.len(),
                "review_reply_count": project.review_annotations.iter().map(|annotation| annotation.replies.len()).sum::<usize>(),
                "sequences": project.sequences.iter().map(|sequence| json!({
                    "id": sequence.id,
                    "name": sequence.name,
                    "width": sequence.width,
                    "height": sequence.height,
                    "frame_rate": sequence.frame_rate,
                    "track_count": sequence.tracks.len()
                })).collect::<Vec<_>>()
            })),
            Err(message) => Self::response_error("PROJECT_ACCESS_ERROR", message),
        }
    }

    #[tool(
        name = "desktop.selection_context",
        description = "Read the live native QiCut desktop workspace, playhead, selected sequence, clip, caption, review note, media asset, and Canvas nodes. The context is read-only and is fresh for three seconds while the desktop is active."
    )]
    fn desktop_selection_context(
        &self,
        Parameters(input): Parameters<QiCutProjectInput>,
    ) -> Json<QiCutToolResponse> {
        match self.desktop_context_snapshot(&input.project_id) {
            Ok(context) => Self::response_ok(context),
            Err((code, message)) => Self::response_error(code, message),
        }
    }

    #[tool(
        name = "desktop.playback_control",
        description = "Control native playback in the open QiCut desktop project. Use action play, pause, or seek; seek requires time_us in integer microseconds. This tool requires a fresh desktop heartbeat and never changes project content."
    )]
    async fn desktop_playback_control(
        &self,
        Parameters(input): Parameters<QiCutDesktopPlaybackControlInput>,
    ) -> Json<QiCutToolResponse> {
        let action = match (input.action.as_str(), input.time_us) {
            ("play", None) => QiCutPlaybackAction::Play,
            ("pause", None) => QiCutPlaybackAction::Pause,
            ("seek", Some(time_us)) => QiCutPlaybackAction::Seek { time_us },
            ("play" | "pause", Some(_)) => {
                return Self::response_error(
                    "INVALID_PLAYBACK_CONTROL",
                    "time_us must be omitted for play and pause actions",
                );
            }
            ("seek", None) => {
                return Self::response_error(
                    "INVALID_PLAYBACK_CONTROL",
                    "time_us is required for a seek action",
                );
            }
            _ => {
                return Self::response_error(
                    "INVALID_PLAYBACK_CONTROL",
                    "action must be play, pause, or seek",
                );
            }
        };
        let snapshot = match self.desktop_context_snapshot(&input.project_id) {
            Ok(snapshot) => snapshot,
            Err((code, message)) => return Self::response_error(code, message),
        };
        if snapshot.get("available").and_then(Value::as_bool) != Some(true)
            || snapshot.get("fresh").and_then(Value::as_bool) != Some(true)
        {
            return Self::response_error(
                "DESKTOP_NOT_ACTIVE",
                "Open the QiCut project in the native desktop and wait for its fresh context heartbeat",
            );
        }
        let Some(context) = snapshot.get("context") else {
            return Self::response_error(
                "DESKTOP_CONTEXT_INVALID",
                "The QiCut desktop context is missing its payload",
            );
        };
        let endpoint: QiCutDesktopIpcEndpoint = match context
            .get("playback_control_endpoint")
            .cloned()
            .and_then(|value| serde_json::from_value(value).ok())
        {
            Some(endpoint) => endpoint,
            None => {
                return Self::response_error(
                    "DESKTOP_PLAYBACK_UNAVAILABLE",
                    "The active QiCut desktop did not publish a playback-control endpoint",
                );
            }
        };
        let active_sequence_id = context
            .get("sequence")
            .and_then(|sequence| sequence.get("id"))
            .and_then(Value::as_str);
        let Some(active_sequence_id) = active_sequence_id else {
            return Self::response_error(
                "DESKTOP_SEQUENCE_UNAVAILABLE",
                "Select a sequence in the QiCut desktop before controlling playback",
            );
        };
        if input
            .sequence_id
            .as_deref()
            .is_some_and(|sequence_id| sequence_id != active_sequence_id)
        {
            return Self::response_error(
                "DESKTOP_SEQUENCE_MISMATCH",
                "The requested sequence is not selected in the QiCut desktop",
            );
        }
        let request_id = format!(
            "mcp_{:x}_{:x}",
            qicut_unix_time_ms(),
            QICUT_DESKTOP_PLAYBACK_SEQUENCE.fetch_add(1, Ordering::Relaxed)
        );
        let request = QiCutPlaybackControlRequest {
            schema_version: QICUT_DESKTOP_IPC_SCHEMA_VERSION,
            request_id,
            project_id: input.project_id,
            sequence_id: Some(active_sequence_id.to_owned()),
            token: String::new(),
            action,
        };
        match qicut_send_playback_control(&endpoint, request).await {
            Ok(response) if response.ok => Self::response_ok(response),
            Ok(response) => Self::response_error(
                "DESKTOP_PLAYBACK_CONTROL_FAILED",
                response.error.unwrap_or_else(|| {
                    "The QiCut desktop rejected the playback command".to_owned()
                }),
            ),
            Err(message) => Self::response_error("DESKTOP_PLAYBACK_IPC_ERROR", message),
        }
    }

    #[tool(
        name = "canvas.inspect",
        description = "Read all Canvas board summaries or one complete board with its notes, groups, media references, generation briefs, and edges. This tool does not modify the project."
    )]
    fn canvas_inspect(
        &self,
        Parameters(input): Parameters<QiCutCanvasInspectInput>,
    ) -> Json<QiCutToolResponse> {
        match self.project_for(&input.project_id) {
            Ok(project) => {
                if let Some(board_id) = input.board_id {
                    match project.canvases.iter().find(|board| board.id == board_id) {
                        Some(board) => Self::response_ok(
                            json!({ "project_id": project.project_id, "revision": project.revision, "board": board }),
                        ),
                        None => Self::response_error(
                            "NOT_FOUND",
                            format!("Canvas board not found: {board_id}"),
                        ),
                    }
                } else {
                    Self::response_ok(json!({
                        "project_id": project.project_id,
                        "revision": project.revision,
                        "boards": project.canvases.iter().map(|board| json!({
                            "id": board.id,
                            "name": board.name,
                            "node_count": board.nodes.len(),
                            "edge_count": board.edges.len(),
                        })).collect::<Vec<_>>()
                    }))
                }
            }
            Err(message) => Self::response_error("PROJECT_ACCESS_ERROR", message),
        }
    }

    #[tool(
        name = "canvas.create",
        description = "Create an empty Canvas board. Board IDs must be globally unique. The project must retain at least one board; this edit is revision-checked and undoable."
    )]
    async fn canvas_create(
        &self,
        Parameters(input): Parameters<QiCutCanvasCreateInput>,
    ) -> Json<QiCutToolResponse> {
        match self.project_for(&input.project_id) {
            Ok(project) if project.revision != input.expected_revision => {
                return Self::response_error(
                    "REVISION_CONFLICT",
                    format!(
                        "expected revision {}, current revision is {}",
                        input.expected_revision, project.revision
                    ),
                );
            }
            Ok(_) => {}
            Err(message) => return Self::response_error("PROJECT_ACCESS_ERROR", message),
        }
        let command = QiCutEditCommand::CreateCanvasBoard {
            board: QiCutCanvasBoard::empty(input.board_id, input.name),
        };
        let store = self.store.clone();
        match tokio::task::spawn_blocking(move || {
            store.apply(&input.operation_id, input.expected_revision, command)
        })
        .await
        {
            Ok(Ok(result)) => Self::response_ok(result),
            Ok(Err(error)) => Self::response_error(error.code(), error.to_string()),
            Err(error) => Self::response_error("INTERNAL", error.to_string()),
        }
    }

    #[tool(
        name = "canvas.delete",
        description = "Delete one Canvas board. A project must retain at least one board; the deletion is revision-checked and undoable."
    )]
    async fn canvas_delete(
        &self,
        Parameters(input): Parameters<QiCutCanvasDeleteInput>,
    ) -> Json<QiCutToolResponse> {
        if let Err(message) = self.project_for(&input.project_id) {
            return Self::response_error("PROJECT_ACCESS_ERROR", message);
        }
        let command = QiCutEditCommand::DeleteCanvasBoard {
            board_id: input.board_id,
        };
        let store = self.store.clone();
        match tokio::task::spawn_blocking(move || {
            store.apply(&input.operation_id, input.expected_revision, command)
        })
        .await
        {
            Ok(Ok(result)) => Self::response_ok(result),
            Ok(Err(error)) => Self::response_error(error.code(), error.to_string()),
            Err(error) => Self::response_error("INTERNAL", error.to_string()),
        }
    }

    #[tool(
        name = "canvas.edit",
        description = "Apply 1-2000 atomic Canvas edits: add/replace/delete typed nodes, connect/disconnect nodes, or rename the board. Every project asset reference and board invariant is validated before commit; edits are revision-checked and undoable."
    )]
    async fn canvas_edit(
        &self,
        Parameters(input): Parameters<QiCutCanvasEditInput>,
    ) -> Json<QiCutToolResponse> {
        if let Err(message) = self.project_for(&input.project_id) {
            return Self::response_error("PROJECT_ACCESS_ERROR", message);
        }
        let command = QiCutEditCommand::EditCanvasBoard {
            board_id: input.board_id,
            edits: input.edits,
        };
        let store = self.store.clone();
        match tokio::task::spawn_blocking(move || {
            store.apply(&input.operation_id, input.expected_revision, command)
        })
        .await
        {
            Ok(Ok(result)) => Self::response_ok(result),
            Ok(Err(error)) => Self::response_error(error.code(), error.to_string()),
            Err(error) => Self::response_error("INTERNAL", error.to_string()),
        }
    }

    #[tool(
        name = "canvas.to_timeline",
        description = "Place the ordered media inputs connected to a Canvas cut node onto one compatible, unlocked timeline track. Video/audio durations come from registered asset metadata; still images use still_duration_us (default 3 seconds). The operation is revision-checked, atomic, undoable, and rejects unresolved generation nodes or non-media inputs."
    )]
    async fn canvas_to_timeline(
        &self,
        Parameters(input): Parameters<QiCutCanvasToTimelineInput>,
    ) -> Json<QiCutToolResponse> {
        match self.project_for(&input.project_id) {
            Ok(project) if project.revision != input.expected_revision => {
                return Self::response_error(
                    "REVISION_CONFLICT",
                    format!(
                        "expected revision {}, current revision is {}",
                        input.expected_revision, project.revision
                    ),
                );
            }
            Ok(_) => {}
            Err(message) => return Self::response_error("PROJECT_ACCESS_ERROR", message),
        }
        let command = QiCutEditCommand::AddCanvasCutToTimeline {
            board_id: input.board_id,
            cut_node_id: input.cut_node_id,
            sequence_id: input.sequence_id,
            track_id: input.track_id,
            start_us: input.start_us,
            still_duration_us: input.still_duration_us,
        };
        let store = self.store.clone();
        match tokio::task::spawn_blocking(move || {
            store.apply(&input.operation_id, input.expected_revision, command)
        })
        .await
        {
            Ok(Ok(result)) => Self::response_ok(result),
            Ok(Err(error)) => Self::response_error(error.code(), error.to_string()),
            Err(error) => Self::response_error("INTERNAL", error.to_string()),
        }
    }

    #[tool(
        name = "sequence.create",
        description = "Create a sequence with standard Video 1 and Audio 1 tracks. The sequence and derived track IDs must be globally unique. Dimensions, rational frame rate, and audio sample rate are validated with the full project; the edit uses optimistic revision checking and is undoable."
    )]
    async fn sequence_create(
        &self,
        Parameters(input): Parameters<QiCutSequenceCreateInput>,
    ) -> Json<QiCutToolResponse> {
        if let Err(message) = self.project_for(&input.project_id) {
            return Self::response_error("PROJECT_ACCESS_ERROR", message);
        }
        let video_track_id = format!("{}_video_1", input.sequence_id);
        let audio_track_id = format!("{}_audio_1", input.sequence_id);
        let sequence = QiCutSequence {
            id: input.sequence_id,
            name: input.name,
            width: input.width,
            height: input.height,
            frame_rate: input.frame_rate,
            audio_sample_rate: input.audio_sample_rate,
            tracks: vec![
                QiCutTrack {
                    id: video_track_id,
                    name: "Video 1".to_owned(),
                    kind: QiCutTrackKind::Video,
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
                QiCutTrack {
                    id: audio_track_id,
                    name: "Audio 1".to_owned(),
                    kind: QiCutTrackKind::Audio,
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
            ],
        };
        let command = QiCutEditCommand::CreateSequence { sequence };
        let store = self.store.clone();
        match tokio::task::spawn_blocking(move || {
            store.apply(&input.operation_id, input.expected_revision, command)
        })
        .await
        {
            Ok(Ok(result)) => Self::response_ok(result),
            Ok(Err(error)) => Self::response_error(error.code(), error.to_string()),
            Err(error) => Self::response_error("INTERNAL", error.to_string()),
        }
    }

    #[tool(
        name = "sequence.update",
        description = "Update a sequence name, pixel dimensions, rational frame rate, or audio sample rate without changing its tracks or clips. Values are validated with the full project; the edit uses optimistic revision checking and is undoable."
    )]
    async fn sequence_update(
        &self,
        Parameters(input): Parameters<QiCutSequenceUpdateInput>,
    ) -> Json<QiCutToolResponse> {
        if let Err(message) = self.project_for(&input.project_id) {
            return Self::response_error("PROJECT_ACCESS_ERROR", message);
        }
        let command = QiCutEditCommand::UpdateSequence {
            sequence_id: input.sequence_id,
            name: input.name,
            width: input.width,
            height: input.height,
            frame_rate: input.frame_rate,
            audio_sample_rate: input.audio_sample_rate,
        };
        let store = self.store.clone();
        match tokio::task::spawn_blocking(move || {
            store.apply(&input.operation_id, input.expected_revision, command)
        })
        .await
        {
            Ok(Ok(result)) => Self::response_ok(result),
            Ok(Err(error)) => Self::response_error(error.code(), error.to_string()),
            Err(error) => Self::response_error("INTERNAL", error.to_string()),
        }
    }

    #[tool(
        name = "sequence.delete",
        description = "Delete a sequence and all its tracks, clips, and captions as one undoable project edit. A project must retain at least one sequence; use history.undo to restore a deletion."
    )]
    async fn sequence_delete(
        &self,
        Parameters(input): Parameters<QiCutSequenceDeleteInput>,
    ) -> Json<QiCutToolResponse> {
        if let Err(message) = self.project_for(&input.project_id) {
            return Self::response_error("PROJECT_ACCESS_ERROR", message);
        }
        let command = QiCutEditCommand::DeleteSequence {
            sequence_id: input.sequence_id,
        };
        let store = self.store.clone();
        match tokio::task::spawn_blocking(move || {
            store.apply(&input.operation_id, input.expected_revision, command)
        })
        .await
        {
            Ok(Ok(result)) => Self::response_ok(result),
            Ok(Err(error)) => Self::response_error(error.code(), error.to_string()),
            Err(error) => Self::response_error("INTERNAL", error.to_string()),
        }
    }

    #[tool(
        name = "project.validate",
        description = "Validate the configured project's schema, IDs, time ranges, asset references, and animation values. This tool does not modify the project."
    )]
    fn project_validate(
        &self,
        Parameters(input): Parameters<QiCutProjectInput>,
    ) -> Json<QiCutToolResponse> {
        match self.project_for(&input.project_id) {
            Ok(project) => {
                let diagnostics = project.diagnostics();
                Self::response_ok(json!({
                    "valid": diagnostics.is_empty(),
                    "revision": project.revision,
                    "diagnostics": diagnostics
                }))
            }
            Err(message) => Self::response_error("PROJECT_ACCESS_ERROR", message),
        }
    }

    #[tool(
        name = "project.import_openfilm",
        description = "Convert the root-level film.html in this QiCut project directory into the active QiCut project. Converts local video, image, and audio clips, source ranges, speed, static geometry, clip fades, and supported CSS visual keyframes. Local iframe pages with #t=in,out or a literal window.film.duration become native compositions for statically positioned text, solid backgrounds, and local images; static opacity, rotation, object-fit, inset crop, blend mode, and anchor styles are mapped to native layers; simple selectors can apply supported style, text, t/s/r, and text-split overrides. OpenFilm left/top and width/height remain static geometry. Unsupported CSS/layout and all JavaScript, Canvas, WebGL, and nested page behavior receive migration diagnostics; no page runtime is used. Replaces project content under the supplied revision precondition."
    )]
    async fn project_import_openfilm(
        &self,
        Parameters(input): Parameters<QiCutOpenFilmImportInput>,
    ) -> Json<QiCutToolResponse> {
        if input.film_relative_path != "film.html" {
            return Self::response_error(
                "UNSUPPORTED_FILM_PATH",
                "film_relative_path must be the root-level film.html in the authorized project directory.",
            );
        }
        let project = match self.project_for(&input.project_id) {
            Ok(project) => project,
            Err(message) => return Self::response_error("PROJECT_ACCESS_ERROR", message),
        };
        let film_path = match self.store.resolve_asset_path("film.html") {
            Ok(path) => path,
            Err(error) => return Self::response_error(error.code(), error.to_string()),
        };
        let imported = match QiCutOpenFilmImporter::from_environment()
            .import_file(&film_path, project.project_id.clone(), project.name.clone())
            .await
        {
            Ok(imported) => imported,
            Err(error) => return Self::response_error("OPENFILM_IMPORT_FAILED", error.to_string()),
        };
        let diagnostics = imported.diagnostics;
        let imported_clip_count = imported.imported_clip_count;
        let skipped_element_count = imported.skipped_element_count;
        let command = QiCutEditCommand::ReplaceProjectContent {
            assets: imported.project.assets,
            sequences: imported.project.sequences,
            compositions: imported.project.compositions,
        };
        let store = self.store.clone();
        match tokio::task::spawn_blocking(move || {
            store.apply(&input.operation_id, input.expected_revision, command)
        })
        .await
        {
            Ok(Ok(mutation)) => Self::response_ok(json!({
                "mutation": mutation,
                "imported_clip_count": imported_clip_count,
                "skipped_element_count": skipped_element_count,
                "diagnostics": diagnostics
            })),
            Ok(Err(error)) => Self::response_error(error.code(), error.to_string()),
            Err(error) => Self::response_error("INTERNAL", error.to_string()),
        }
    }

    #[tool(
        name = "timeline.inspect",
        description = "Read one sequence's tracks and clips, including source ranges, timeline start, speed, and current project revision."
    )]
    fn timeline_inspect(
        &self,
        Parameters(input): Parameters<QiCutTimelineInput>,
    ) -> Json<QiCutToolResponse> {
        match self.project_for(&input.project_id) {
            Ok(project) => match project
                .sequences
                .iter()
                .find(|sequence| sequence.id == input.sequence_id)
            {
                Some(sequence) => Self::response_ok(json!({
                    "project_id": project.project_id,
                    "revision": project.revision,
                    "sequence_id": sequence.id,
                    "frame_rate": sequence.frame_rate,
                    "tracks": sequence.tracks
                })),
                None => Self::response_error("NOT_FOUND", "sequence_id was not found"),
            },
            Err(message) => Self::response_error("PROJECT_ACCESS_ERROR", message),
        }
    }

    #[tool(
        name = "review.inspect",
        description = "Read persistent review notes anchored to sequence time and optional normalized frame regions. Filter by sequence, exact time/range, and resolved state. Point notes match only their exact time; range ends are exclusive."
    )]
    fn review_inspect(
        &self,
        Parameters(input): Parameters<QiCutReviewInspectInput>,
    ) -> Json<QiCutToolResponse> {
        let project = match self.project_for(&input.project_id) {
            Ok(project) => project,
            Err(message) => return Self::response_error("PROJECT_ACCESS_ERROR", message),
        };
        if let Some(sequence_id) = input.sequence_id.as_deref()
            && !project
                .sequences
                .iter()
                .any(|sequence| sequence.id == sequence_id)
        {
            return Self::response_error("NOT_FOUND", "sequence_id was not found");
        }
        let mut annotations = project
            .review_annotations
            .iter()
            .filter(|annotation| {
                input
                    .sequence_id
                    .as_deref()
                    .is_none_or(|sequence_id| annotation.sequence_id == sequence_id)
                    && (input.include_resolved || !annotation.resolved)
                    && input.at_us.is_none_or(|at_us| {
                        if let Some(end_us) = annotation.end_us {
                            annotation.start_us <= at_us && at_us < end_us
                        } else {
                            annotation.start_us == at_us
                        }
                    })
            })
            .collect::<Vec<_>>();
        annotations.sort_by(|left, right| {
            left.sequence_id
                .cmp(&right.sequence_id)
                .then_with(|| left.start_us.cmp(&right.start_us))
                .then_with(|| left.id.cmp(&right.id))
        });
        let reply_count = annotations
            .iter()
            .map(|annotation| annotation.replies.len())
            .sum::<usize>();
        Self::response_ok(json!({
            "project_id": project.project_id,
            "revision": project.revision,
            "sequence_id": input.sequence_id,
            "at_us": input.at_us,
            "annotation_count": annotations.len(),
            "reply_count": reply_count,
            "annotations": annotations
        }))
    }

    #[tool(
        name = "review.annotation.set",
        description = "Create or replace a project review note. Notes can be anchored to a point or time range and can include an optional normalized frame rectangle; all edits are revision-checked, undoable, and persisted in the QiCut project."
    )]
    async fn review_annotation_set(
        &self,
        Parameters(input): Parameters<QiCutReviewAnnotationSetInput>,
    ) -> Json<QiCutToolResponse> {
        if let Err(message) = self.project_for(&input.project_id) {
            return Self::response_error("PROJECT_ACCESS_ERROR", message);
        }
        let command = QiCutEditCommand::SetReviewAnnotation {
            annotation: input.annotation,
        };
        let store = self.store.clone();
        match tokio::task::spawn_blocking(move || {
            store.apply(&input.operation_id, input.expected_revision, command)
        })
        .await
        {
            Ok(Ok(result)) => Self::response_ok(result),
            Ok(Err(error)) => Self::response_error(error.code(), error.to_string()),
            Err(error) => Self::response_error("INTERNAL", error.to_string()),
        }
    }

    #[tool(
        name = "review.annotation.delete",
        description = "Delete a review note by ID. The edit is revision-checked, undoable, and persisted with the project history."
    )]
    async fn review_annotation_delete(
        &self,
        Parameters(input): Parameters<QiCutReviewAnnotationDeleteInput>,
    ) -> Json<QiCutToolResponse> {
        if let Err(message) = self.project_for(&input.project_id) {
            return Self::response_error("PROJECT_ACCESS_ERROR", message);
        }
        let command = QiCutEditCommand::DeleteReviewAnnotation {
            annotation_id: input.annotation_id,
        };
        let store = self.store.clone();
        match tokio::task::spawn_blocking(move || {
            store.apply(&input.operation_id, input.expected_revision, command)
        })
        .await
        {
            Ok(Ok(result)) => Self::response_ok(result),
            Ok(Err(error)) => Self::response_error(error.code(), error.to_string()),
            Err(error) => Self::response_error("INTERNAL", error.to_string()),
        }
    }

    #[tool(
        name = "review.reply.set",
        description = "Create or replace a reply in one review annotation thread. Replies are ordered, revision-checked, undoable, validated, and persisted with the project."
    )]
    async fn review_reply_set(
        &self,
        Parameters(input): Parameters<QiCutReviewReplySetInput>,
    ) -> Json<QiCutToolResponse> {
        if let Err(message) = self.project_for(&input.project_id) {
            return Self::response_error("PROJECT_ACCESS_ERROR", message);
        }
        let command = QiCutEditCommand::SetReviewReply {
            annotation_id: input.annotation_id,
            reply: input.reply,
        };
        let store = self.store.clone();
        match tokio::task::spawn_blocking(move || {
            store.apply(&input.operation_id, input.expected_revision, command)
        })
        .await
        {
            Ok(Ok(result)) => Self::response_ok(result),
            Ok(Err(error)) => Self::response_error(error.code(), error.to_string()),
            Err(error) => Self::response_error("INTERNAL", error.to_string()),
        }
    }

    #[tool(
        name = "review.reply.delete",
        description = "Delete one reply by ID from a review annotation thread. The edit is revision-checked, undoable, and persisted with the project history."
    )]
    async fn review_reply_delete(
        &self,
        Parameters(input): Parameters<QiCutReviewReplyDeleteInput>,
    ) -> Json<QiCutToolResponse> {
        if let Err(message) = self.project_for(&input.project_id) {
            return Self::response_error("PROJECT_ACCESS_ERROR", message);
        }
        let command = QiCutEditCommand::DeleteReviewReply {
            annotation_id: input.annotation_id,
            reply_id: input.reply_id,
        };
        let store = self.store.clone();
        match tokio::task::spawn_blocking(move || {
            store.apply(&input.operation_id, input.expected_revision, command)
        })
        .await
        {
            Ok(Ok(result)) => Self::response_ok(result),
            Ok(Err(error)) => Self::response_error(error.code(), error.to_string()),
            Err(error) => Self::response_error("INTERNAL", error.to_string()),
        }
    }

    #[tool(
        name = "animation.inspect",
        description = "Read native compositions, layers, and keyframe tracks. Use engine.capabilities to discover the supported animated properties."
    )]
    fn animation_inspect(
        &self,
        Parameters(input): Parameters<QiCutProjectInput>,
    ) -> Json<QiCutToolResponse> {
        match self.project_for(&input.project_id) {
            Ok(project) => Self::response_ok(json!({
                "project_id": project.project_id,
                "revision": project.revision,
                "compositions": project.compositions
            })),
            Err(message) => Self::response_error("PROJECT_ACCESS_ERROR", message),
        }
    }

    #[tool(
        name = "animation.sample",
        description = "Evaluate one layer property at a composition-local time without changing the project. Linear tracks interpolate linearly, Hold tracks retain the left value until the next keyframe, and Bezier tracks use the keyframe's bounded x1/y1/x2/y2 curve (or the default curve when omitted). Composition position, scale, anchor, rotation, opacity, and text keyframes are also rendered by preview and export."
    )]
    fn animation_sample(
        &self,
        Parameters(input): Parameters<QiCutAnimationSampleInput>,
    ) -> Json<QiCutToolResponse> {
        let project = match self.project_for(&input.project_id) {
            Ok(project) => project,
            Err(message) => return Self::response_error("PROJECT_ACCESS_ERROR", message),
        };
        let Some(composition) = project
            .compositions
            .iter()
            .find(|composition| composition.id == input.composition_id)
        else {
            return Self::response_error("NOT_FOUND", "composition_id was not found");
        };
        if input.time_us > composition.duration_us {
            return Self::response_error(
                "TIME_OUT_OF_RANGE",
                "time_us exceeds the composition duration",
            );
        }
        let Some(layer) = composition
            .layers
            .iter()
            .find(|layer| layer.id == input.layer_id)
        else {
            return Self::response_error("NOT_FOUND", "layer_id was not found");
        };
        let Some(track) = layer
            .animations
            .iter()
            .find(|track| track.property == input.property)
        else {
            return Self::response_error("NOT_FOUND", "animation property track was not found");
        };
        match track.sample(input.time_us) {
            Some(value) => Self::response_ok(json!({
                "project_id": project.project_id,
                "revision": project.revision,
                "composition_id": composition.id,
                "layer_id": layer.id,
                "property": input.property,
                "time_us": input.time_us,
                "value": value
            })),
            None => Self::response_error(
                "INVALID_ANIMATION_TRACK",
                "animation track has no keyframes or contains incompatible keyframe values",
            ),
        }
    }

    #[tool(
        name = "media.probe",
        description = "Inspect a media file inside the authorized QiCut project using FFprobe. Returns duration, format, video dimensions/rate, audio layout, size, and bitrate. It reads only the project-relative file and does not modify the project."
    )]
    async fn media_probe(
        &self,
        Parameters(input): Parameters<QiCutMediaProbeInput>,
    ) -> Json<QiCutToolResponse> {
        if let Err(message) = self.project_for(&input.project_id) {
            return Self::response_error("PROJECT_ACCESS_ERROR", message);
        }
        let media_path = match self.store.resolve_asset_path(&input.relative_path) {
            Ok(path) => path,
            Err(error) => return Self::response_error(error.code(), error.to_string()),
        };
        match QiCutMediaProbe::from_environment()
            .probe_file(media_path)
            .await
        {
            Ok(info) => Self::response_ok(json!({
                "project_id": input.project_id,
                "relative_path": input.relative_path,
                "info": info
            })),
            Err(error) => Self::response_error("MEDIA_PROBE_FAILED", error.to_string()),
        }
    }

    #[tool(
        name = "media.library_search",
        description = "Search QiCut's bundled offline CC0 sound-effect library in English or Chinese. Returns stable library_asset_id values, localized names, category, duration, tags, size, license, and relevance score. The initial bundled catalog contains 20 sound effects; music, voice, sticker, image/video search, and remote providers are not included."
    )]
    async fn media_library_search(
        &self,
        Parameters(input): Parameters<QiCutBuiltinSoundSearchInput>,
    ) -> Json<QiCutToolResponse> {
        if let Err(message) = self.project_for(&input.project_id) {
            return Self::response_error("PROJECT_ACCESS_ERROR", message);
        }
        match qicut_search_builtin_sounds(&input.query, input.limit.unwrap_or(25)) {
            Ok(results) => Self::response_ok(json!({
                "project_id": input.project_id,
                "library": "qicut://library/cc0",
                "result_count": results.len(),
                "results": results
            })),
            Err(error) => Self::response_error("LIBRARY_SEARCH_FAILED", error.to_string()),
        }
    }

    #[tool(
        name = "media.library_take",
        description = "Copy one selected built-in CC0 sound effect into the authorized project's managed media folder and register it as an audio asset with source/license provenance. Use the exact library_asset_id returned by media.library_search, plus a new asset_id, expected_revision, and operation_id."
    )]
    async fn media_library_take(
        &self,
        Parameters(input): Parameters<QiCutBuiltinSoundTakeInput>,
    ) -> Json<QiCutToolResponse> {
        if let Err(message) = self.project_for(&input.project_id) {
            return Self::response_error("PROJECT_ACCESS_ERROR", message);
        }
        let Some(sound) = qicut_builtin_sound(&input.library_asset_id).copied() else {
            return Self::response_error(
                "LIBRARY_ASSET_NOT_FOUND",
                "library_asset_id was not found",
            );
        };
        let store = self.store.clone();
        let result = tokio::task::spawn_blocking(move || {
            let mut temporary = tempfile::Builder::new()
                .prefix("QiCut-Library-")
                .suffix(".m4a")
                .tempfile()
                .map_err(|error| error.to_string())?;
            temporary
                .write_all(sound.data)
                .map_err(|error| error.to_string())?;
            temporary
                .as_file()
                .sync_all()
                .map_err(|error| error.to_string())?;
            store
                .import_media_file_with_provenance(
                    temporary.path(),
                    QiCutMediaImportRequest {
                        asset_id: input.asset_id,
                        kind: QiCutAssetKind::Audio,
                        duration_us: Some(sound.duration_us),
                        expected_revision: input.expected_revision,
                        operation_id: input.operation_id,
                        provenance: Some(QiCutAssetProvenance {
                            source: format!("qicut://library/cc0/{}", sound.id),
                            license: Some(sound.license.to_owned()),
                            attribution: Some("OpenFilm bundled CC0 sound library".to_owned()),
                        }),
                    },
                )
                .map_err(|error| error.to_string())
        })
        .await;
        match result {
            Ok(Ok((asset, mutation))) => Self::response_ok(json!({
                "asset": asset,
                "mutation": mutation,
                "library_asset_id": sound.id,
                "license": sound.license
            })),
            Ok(Err(error)) => Self::response_error("MEDIA_LIBRARY_TAKE_FAILED", error),
            Err(error) => Self::response_error(
                "MEDIA_LIBRARY_TAKE_FAILED",
                format!("library take task failed: {error}"),
            ),
        }
    }

    #[tool(
        name = "media.search_local",
        description = "Search an explicitly selected local media folder for video, audio, and image files. This is an offline directory catalog: it makes no network requests, does not follow symbolic links, limits traversal to 20,000 entries and depth 8, and returns absolute paths that can be passed to media.import. Supports a case-insensitive query and optional video/audio/image filter."
    )]
    async fn media_search_local(
        &self,
        Parameters(input): Parameters<QiCutLocalMediaSearchInput>,
    ) -> Json<QiCutToolResponse> {
        if let Err(message) = self.project_for(&input.project_id) {
            return Self::response_error("PROJECT_ACCESS_ERROR", message);
        }
        let kind = input.kind;
        let root_path = std::path::PathBuf::from(input.root_path);
        let query = input.query;
        let limit = input.limit.unwrap_or(25);
        match tokio::task::spawn_blocking(move || {
            qicut_search_local_media(root_path, &query, kind, limit)
        })
        .await
        {
            Ok(Ok(result)) => Self::response_ok(json!(result)),
            Ok(Err(error)) => Self::response_error("LOCAL_MEDIA_SEARCH_FAILED", error.to_string()),
            Err(error) => Self::response_error(
                "LOCAL_MEDIA_SEARCH_FAILED",
                format!("local catalog task failed: {error}"),
            ),
        }
    }

    #[tool(
        name = "media.thumbnail",
        description = "Generate or reuse a cached PNG thumbnail for a registered image or video asset. Video time is an integer microsecond offset; images use time zero. Dimensions are bounded and aspect ratio is preserved. This reads only project-local assets and does not mutate the project manifest."
    )]
    async fn media_thumbnail(
        &self,
        Parameters(input): Parameters<QiCutMediaThumbnailInput>,
    ) -> CallToolResult {
        let project = match self.project_for(&input.project_id) {
            Ok(project) => project,
            Err(message) => {
                return CallToolResult::structured_error(json!({
                    "code": "PROJECT_ACCESS_ERROR",
                    "message": message
                }));
            }
        };
        let store = self.store.clone();
        let engine = QiCutRenderEngine::from_environment();
        let thumbnail = match engine
            .render_asset_thumbnail(
                &store,
                &project,
                &input.asset_id,
                input.time_us,
                input.max_width,
                input.max_height,
            )
            .await
        {
            Ok(thumbnail) => thumbnail,
            Err(error) => {
                return CallToolResult::structured_error(json!({
                    "code": error.code(),
                    "message": error.to_string()
                }));
            }
        };
        let filename = std::path::Path::new(&thumbnail.cache_relative_path)
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default();
        let path = match store.resolve_thumbnail_cache_path(filename) {
            Ok(path) => path,
            Err(error) => {
                return CallToolResult::structured_error(json!({
                    "code": error.code(),
                    "message": error.to_string()
                }));
            }
        };
        let image_bytes = match tokio::fs::read(path).await {
            Ok(bytes) if bytes.len() <= 16 * 1024 * 1024 => bytes,
            Ok(bytes) => {
                return CallToolResult::structured_error(json!({
                    "code": "THUMBNAIL_TOO_LARGE",
                    "message": "Cached thumbnail exceeds the 16 MiB MCP inline image limit.",
                    "size_bytes": bytes.len(),
                    "cache_relative_path": thumbnail.cache_relative_path
                }));
            }
            Err(error) => {
                return CallToolResult::structured_error(json!({
                    "code": "THUMBNAIL_READ_FAILED",
                    "message": error.to_string()
                }));
            }
        };
        let mut response = CallToolResult::success(vec![
            ContentBlock::image(
                base64::Engine::encode(&base64::engine::general_purpose::STANDARD, image_bytes),
                "image/png",
            ),
            ContentBlock::text(format!(
                "QiCut thumbnail: asset {} at {} us, cache {}.",
                thumbnail.asset_id,
                thumbnail.time_us,
                if thumbnail.cache_hit {
                    "hit"
                } else {
                    "generated"
                }
            )),
        ]);
        response.structured_content = Some(json!(thumbnail));
        response
    }

    #[tool(
        name = "media.waveform",
        description = "Analyze a bounded source-time window of a registered audio or video asset and return normalized min/max/RMS amplitude bins. This is intended for waveform display, silence detection, and audio-aware edit decisions. Requests cover at most 300 seconds, use 1–60 bins per second, read only local project media, and do not mutate the project manifest."
    )]
    async fn media_waveform(
        &self,
        Parameters(input): Parameters<QiCutMediaWaveformInput>,
    ) -> Json<QiCutToolResponse> {
        let project = match self.project_for(&input.project_id) {
            Ok(project) => project,
            Err(message) => return Self::response_error("PROJECT_ACCESS_ERROR", message),
        };
        let store = self.store.clone();
        let engine = QiCutRenderEngine::from_environment();
        match engine
            .analyze_asset_waveform(
                &store,
                &project,
                &input.asset_id,
                input.start_us,
                input.end_us,
                input.bins_per_second,
            )
            .await
        {
            Ok(result) => Self::response_ok(json!(result)),
            Err(error) => Self::response_error(error.code(), error.to_string()),
        }
    }

    #[tool(
        name = "audio.loudness_analysis",
        description = "Measure integrated loudness, loudness range, and true peak of the sequence's rendered audio mix using FFmpeg EBU R128 analysis. Supports an optional timeline range and does not modify the project. Supply the current expected_revision."
    )]
    async fn audio_loudness_analysis(
        &self,
        Parameters(input): Parameters<QiCutAudioLoudnessInput>,
    ) -> Json<QiCutToolResponse> {
        let project = match self.project_for(&input.project_id) {
            Ok(project) => project,
            Err(message) => return Self::response_error("PROJECT_ACCESS_ERROR", message),
        };
        if project.revision != input.expected_revision {
            return Self::response_error(
                "REVISION_CONFLICT",
                format!(
                    "expected revision {}, actual {}",
                    input.expected_revision, project.revision
                ),
            );
        }
        if !qicut_render_range_input_is_valid(input.from_us, input.to_us) {
            return Self::response_error(
                "INVALID_TIME_RANGE",
                "from_us and to_us must be supplied together, with from_us less than to_us",
            );
        }
        let engine = QiCutRenderEngine::from_environment();
        match engine
            .analyze_sequence_loudness(
                &self.store,
                &project,
                &input.sequence_id,
                input.from_us,
                input.to_us,
            )
            .await
        {
            Ok(result) => Self::response_ok(json!(result)),
            Err(error) => Self::response_error(error.code(), error.to_string()),
        }
    }

    #[tool(
        name = "media.import",
        description = "Probe and copy one local media file into the authorized QiCut project's media folder, then register it as an asset. The caller supplies a project-relative-safe asset ID, expected revision, and unique operation ID. Network media sources are not supported."
    )]
    async fn media_import(
        &self,
        Parameters(input): Parameters<QiCutMediaImportInput>,
    ) -> Json<QiCutToolResponse> {
        if let Err(message) = self.project_for(&input.project_id) {
            return Self::response_error("PROJECT_ACCESS_ERROR", message);
        }
        let source_path = match self
            .store
            .canonicalize_local_media_source(&input.source_path)
        {
            Ok(path) => path,
            Err(error) => return Self::response_error(error.code(), error.to_string()),
        };
        let analysis =
            match qicut_analyze_media_import(&QiCutMediaProbe::from_environment(), &source_path)
                .await
            {
                Ok(analysis) => analysis,
                Err(qicut_media::QiCutMediaImportAnalysisError::Probe(error)) => {
                    return Self::response_error("MEDIA_PROBE_FAILED", error.to_string());
                }
                Err(qicut_media::QiCutMediaImportAnalysisError::UnsupportedMedia) => {
                    return Self::response_error(
                        "UNSUPPORTED_MEDIA",
                        "FFprobe did not find a supported audio or video stream.",
                    );
                }
            };
        let store = self.store.clone();
        let asset_id = input.asset_id;
        let operation_id = input.operation_id;
        let expected_revision = input.expected_revision;
        match tokio::task::spawn_blocking(move || {
            store.import_media_file(
                source_path,
                &asset_id,
                analysis.kind,
                analysis.duration_us,
                expected_revision,
                &operation_id,
            )
        })
        .await
        {
            Ok(Ok((asset, mutation))) => Self::response_ok(json!({
                "asset": asset,
                "mutation": mutation,
                "media_info": analysis.media_info
            })),
            Ok(Err(error)) => Self::response_error(error.code(), error.to_string()),
            Err(error) => Self::response_error("INTERNAL", error.to_string()),
        }
    }

    #[tool(
        name = "media.lut_import",
        description = "Validate and copy one local 3D .cube LUT into QiCut-managed project storage. Supports edge sizes 2-33, finite RGB entries, and optional TITLE/DOMAIN directives; rejects 1D LUTs and network paths. The project registers it with revision checking so clip.set_effects can reference its lut_id."
    )]
    async fn media_lut_import(
        &self,
        Parameters(input): Parameters<QiCutMediaLutImportInput>,
    ) -> Json<QiCutToolResponse> {
        if let Err(message) = self.project_for(&input.project_id) {
            return Self::response_error("PROJECT_ACCESS_ERROR", message);
        }
        let store = self.store.clone();
        let lut_id = input.lut_id;
        let source_path = input.source_path;
        let expected_revision = input.expected_revision;
        let operation_id = input.operation_id;
        match tokio::task::spawn_blocking(move || {
            store.import_lut_file(&source_path, &lut_id, expected_revision, &operation_id)
        })
        .await
        {
            Ok(Ok((lut, mutation))) => Self::response_ok(json!({
                "lut": lut,
                "mutation": mutation,
            })),
            Ok(Err(error)) => Self::response_error(error.code(), error.to_string()),
            Err(error) => Self::response_error("INTERNAL", error.to_string()),
        }
    }

    #[tool(
        name = "lut.remove",
        description = "Remove a registered 3D LUT from the QiCut project through a revision-checked undoable command. The LUT cannot be removed while any clip uses it; the managed file is retained for durable undo."
    )]
    async fn lut_remove(
        &self,
        Parameters(input): Parameters<QiCutLutRemoveInput>,
    ) -> Json<QiCutToolResponse> {
        if let Err(message) = self.project_for(&input.project_id) {
            return Self::response_error("PROJECT_ACCESS_ERROR", message);
        }
        let store = self.store.clone();
        match tokio::task::spawn_blocking(move || {
            store.apply(
                &input.operation_id,
                input.expected_revision,
                QiCutEditCommand::RemoveLut {
                    lut_id: input.lut_id,
                },
            )
        })
        .await
        {
            Ok(Ok(mutation)) => Self::response_ok(mutation),
            Ok(Err(error)) => Self::response_error(error.code(), error.to_string()),
            Err(error) => Self::response_error("INTERNAL", error.to_string()),
        }
    }

    #[tool(
        name = "asset.relink",
        description = "Reconnect an existing stable asset ID to a local replacement file. The file is probed, copied to a content-addressed QiCut media path, and committed as a revision-checked edit. Earlier managed media is retained so undo can restore the previous asset path."
    )]
    async fn asset_relink(
        &self,
        Parameters(input): Parameters<QiCutAssetRelinkInput>,
    ) -> Json<QiCutToolResponse> {
        if let Err(message) = self.project_for(&input.project_id) {
            return Self::response_error("PROJECT_ACCESS_ERROR", message);
        }
        let source_path = match self
            .store
            .canonicalize_local_media_source(&input.source_path)
        {
            Ok(path) => path,
            Err(error) => return Self::response_error(error.code(), error.to_string()),
        };
        let info = match QiCutMediaProbe::from_environment()
            .probe_file(&source_path)
            .await
        {
            Ok(info) => info,
            Err(error) => return Self::response_error("MEDIA_PROBE_FAILED", error.to_string()),
        };
        let extension = source_path
            .extension()
            .and_then(|extension| extension.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        let is_image = matches!(
            extension.as_str(),
            "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "tif" | "tiff" | "avif"
        );
        let kind = if is_image && !info.video_streams.is_empty() {
            QiCutAssetKind::Image
        } else if !info.video_streams.is_empty() {
            QiCutAssetKind::Video
        } else if !info.audio_streams.is_empty() {
            QiCutAssetKind::Audio
        } else {
            return Self::response_error(
                "UNSUPPORTED_MEDIA",
                "FFprobe did not find a supported audio or video stream.",
            );
        };
        let duration_us = if kind == QiCutAssetKind::Image {
            None
        } else {
            info.duration_us.filter(|duration| *duration > 0)
        };
        let store = self.store.clone();
        let asset_id = input.asset_id;
        let operation_id = input.operation_id;
        let expected_revision = input.expected_revision;
        match tokio::task::spawn_blocking(move || {
            store.relink_media_file(
                source_path,
                &asset_id,
                kind,
                duration_us,
                expected_revision,
                &operation_id,
            )
        })
        .await
        {
            Ok(Ok((asset, mutation))) => Self::response_ok(json!({
                "asset": asset,
                "mutation": mutation,
                "media_info": info
            })),
            Ok(Err(error)) => Self::response_error(error.code(), error.to_string()),
            Err(error) => Self::response_error("INTERNAL", error.to_string()),
        }
    }

    #[tool(
        name = "preview.render_frame",
        description = "Render one deterministic frame from a sequence through the same native timeline graph used by export. Saves a PNG in project exports and returns the image content to the AI host. Requires the current project revision."
    )]
    async fn preview_render_frame(
        &self,
        Parameters(input): Parameters<QiCutPreviewInput>,
    ) -> CallToolResult {
        let project = match self.project_for(&input.project_id) {
            Ok(project) => project,
            Err(message) => {
                return CallToolResult::structured_error(json!({
                    "code": "PROJECT_ACCESS_ERROR",
                    "message": message
                }));
            }
        };
        if project.revision != input.expected_revision {
            return CallToolResult::structured_error(json!({
                "code": "REVISION_CONFLICT",
                "expected_revision": input.expected_revision,
                "actual_revision": project.revision
            }));
        }
        let output_relative_path = format!("exports/{}", input.output_name);
        let store = self.store.clone();
        let engine = QiCutRenderEngine::from_environment();
        let result = match engine
            .render_frame(
                &store,
                &project,
                &input.sequence_id,
                input.time_us,
                &output_relative_path,
                input.overwrite,
            )
            .await
        {
            Ok(result) => result,
            Err(error) => {
                return CallToolResult::structured_error(json!({
                    "code": "PREVIEW_RENDER_FAILED",
                    "message": error.to_string()
                }));
            }
        };
        let path = match store.resolve_export_path(&output_relative_path) {
            Ok(path) => path,
            Err(error) => {
                return CallToolResult::structured_error(json!({
                    "code": error.code(),
                    "message": error.to_string()
                }));
            }
        };
        let image_bytes = match tokio::fs::read(path).await {
            Ok(bytes) if bytes.len() <= 16 * 1024 * 1024 => bytes,
            Ok(bytes) => {
                return CallToolResult::structured_error(json!({
                    "code": "PREVIEW_TOO_LARGE",
                    "message": "Rendered preview exceeds the 16 MiB MCP inline image limit.",
                    "size_bytes": bytes.len(),
                    "output_relative_path": output_relative_path
                }));
            }
            Err(error) => {
                return CallToolResult::structured_error(json!({
                    "code": "PREVIEW_READ_FAILED",
                    "message": error.to_string()
                }));
            }
        };
        let mut response = CallToolResult::success(vec![
            ContentBlock::image(
                base64::Engine::encode(&base64::engine::general_purpose::STANDARD, image_bytes),
                "image/png",
            ),
            ContentBlock::text(format!(
                "QiCut preview: {} at {} us, project revision {}.",
                result.output_relative_path, input.time_us, result.project_revision
            )),
        ]);
        response.structured_content = Some(json!(result));
        response
    }

    #[tool(
        name = "preview.step_frame",
        description = "Render the previous or next exact frame on the sequence frame-rate grid from a supplied time. Uses the current project revision and the same native render graph as preview and export."
    )]
    async fn preview_step_frame(
        &self,
        Parameters(input): Parameters<QiCutFrameStepInput>,
    ) -> CallToolResult {
        let project = match self.project_for(&input.project_id) {
            Ok(project) => project,
            Err(message) => {
                return CallToolResult::structured_error(json!({
                    "code": "PROJECT_ACCESS_ERROR",
                    "message": message
                }));
            }
        };
        if project.revision != input.expected_revision {
            return CallToolResult::structured_error(json!({
                "code": "REVISION_CONFLICT",
                "expected_revision": input.expected_revision,
                "actual_revision": project.revision
            }));
        }
        let Some(sequence) = project
            .sequences
            .iter()
            .find(|sequence| sequence.id == input.sequence_id)
        else {
            return CallToolResult::structured_error(json!({
                "code": "NOT_FOUND",
                "message": "sequence_id was not found"
            }));
        };
        let duration_us = sequence
            .tracks
            .iter()
            .flat_map(|track| {
                track
                    .clips
                    .iter()
                    .filter_map(|clip| clip.start_us.checked_add(clip.timeline_duration_us()?))
                    .chain(track.captions.iter().map(|cue| cue.end_us))
            })
            .max()
            .unwrap_or(0)
            .max(1);
        let direction = match input.direction {
            QiCutFrameStepDirection::Previous => -1,
            QiCutFrameStepDirection::Next => 1,
        };
        let time_us = match qicut_step_frame_time_us(
            sequence.frame_rate,
            duration_us,
            input.at_us,
            direction,
        ) {
            Ok(time_us) => time_us,
            Err(message) => {
                return CallToolResult::structured_error(json!({
                    "code": "INVALID_FRAME_STEP",
                    "message": message
                }));
            }
        };
        let mut response = self
            .preview_render_frame(Parameters(QiCutPreviewInput {
                project_id: input.project_id,
                expected_revision: input.expected_revision,
                sequence_id: input.sequence_id,
                time_us,
                output_name: input.output_name,
                overwrite: input.overwrite,
            }))
            .await;
        response.content.push(ContentBlock::text(format!(
            "Adjacent frame timestamp: {time_us} us."
        )));
        response
    }

    #[tool(
        name = "render.preset.create",
        description = "Create a durable project-scoped export preset for MP4 or alpha MOV, resolution scaling, timeline range, motion blur, and loudness normalization. The preset ID is a stable lowercase key; at most 100 presets are retained per project."
    )]
    fn render_preset_create(
        &self,
        Parameters(input): Parameters<QiCutRenderPresetInput>,
    ) -> Json<QiCutToolResponse> {
        if let Err(message) = self.project_for(&input.project_id) {
            return Self::response_error("PROJECT_ACCESS_ERROR", message);
        }
        let now = qicut_unix_time_ms();
        let render = input.render_options();
        let preset = QiCutRenderPreset {
            preset_id: input.preset_id,
            name: input.name,
            render,
            created_at_unix_ms: now,
            updated_at_unix_ms: now,
        };
        match self.render_jobs.create_preset(preset) {
            Ok(preset) => Self::response_ok(preset),
            Err(code) => Self::response_error(
                code,
                match code {
                    "INVALID_PRESET" => "preset ID, name, or render settings are invalid",
                    "PRESET_LIMIT_REACHED" => {
                        "the project already has the maximum number of export presets"
                    }
                    "PRESET_ID_CONFLICT" => "an export preset with this ID already exists",
                    _ => "export preset could not be durably saved",
                },
            ),
        }
    }

    #[tool(
        name = "render.preset.list",
        description = "List durable export presets for a QiCut project, including the exact render settings and timestamps."
    )]
    fn render_preset_list(
        &self,
        Parameters(input): Parameters<QiCutProjectInput>,
    ) -> Json<QiCutToolResponse> {
        if let Err(message) = self.project_for(&input.project_id) {
            return Self::response_error("PROJECT_ACCESS_ERROR", message);
        }
        match self.render_jobs.list_presets(&input.project_id) {
            Ok(presets) => Self::response_ok(presets),
            Err(code) => Self::response_error(code, "export presets are unavailable"),
        }
    }

    #[tool(
        name = "render.preset.update",
        description = "Replace the name and complete render settings for an existing project export preset."
    )]
    fn render_preset_update(
        &self,
        Parameters(input): Parameters<QiCutRenderPresetInput>,
    ) -> Json<QiCutToolResponse> {
        if let Err(message) = self.project_for(&input.project_id) {
            return Self::response_error("PROJECT_ACCESS_ERROR", message);
        }
        let previous = match self
            .render_jobs
            .get_preset(&input.project_id, &input.preset_id)
        {
            Ok(preset) => preset,
            Err(code) => return Self::response_error(code, "export preset was not found"),
        };
        let render = input.render_options();
        let preset = QiCutRenderPreset {
            preset_id: input.preset_id,
            name: input.name,
            render,
            created_at_unix_ms: previous.created_at_unix_ms,
            updated_at_unix_ms: qicut_unix_time_ms(),
        };
        match self.render_jobs.update_preset(preset) {
            Ok(preset) => Self::response_ok(preset),
            Err(code) => Self::response_error(
                code,
                if code == "INVALID_PRESET" {
                    "preset name or render settings are invalid"
                } else {
                    "export preset could not be durably updated"
                },
            ),
        }
    }

    #[tool(
        name = "render.preset.delete",
        description = "Delete a project export preset. Existing render jobs keep their pinned settings."
    )]
    fn render_preset_delete(
        &self,
        Parameters(input): Parameters<QiCutRenderPresetIdInput>,
    ) -> Json<QiCutToolResponse> {
        if let Err(message) = self.project_for(&input.project_id) {
            return Self::response_error("PROJECT_ACCESS_ERROR", message);
        }
        match self
            .render_jobs
            .delete_preset(&input.project_id, &input.preset_id)
        {
            Ok(()) => Self::response_ok(json!({ "deleted": true, "preset_id": input.preset_id })),
            Err(code) => {
                Self::response_error(code, "export preset was not found or could not be saved")
            }
        }
    }

    #[tool(
        name = "render.export",
        description = "Export a sequence as H.264/AAC MP4, or as a lossless QTRLE/ARGB alpha-capable QuickTime MOV when alpha is true. Set four_k=true for 3840-pixel-wide output or scale to a factor from 0.1 through 8; an explicit scale takes precedence. Set both from_us and to_us to export the timeline interval [from_us, to_us). Set motion_blur=true for temporal supersampling (8 samples by default), or configure samples from 1 to 64 and shutter from 0 to 1 frame. Set loudness_lufs from -70 to -5 to normalize the final audio mix and include before/after EBU R128 measurements in the result. Uses the same deterministic native timeline graph as preview, writes only inside the project exports folder, refuses overwrites unless explicitly enabled, and renders the supplied project revision."
    )]
    async fn render_export(
        &self,
        Parameters(input): Parameters<QiCutRenderInput>,
    ) -> Json<QiCutToolResponse> {
        let project = match self.project_for(&input.project_id) {
            Ok(project) => project,
            Err(message) => return Self::response_error("PROJECT_ACCESS_ERROR", message),
        };
        if project.revision != input.expected_revision {
            return Self::response_error(
                "REVISION_CONFLICT",
                format!(
                    "expected revision {}, actual {}",
                    input.expected_revision, project.revision
                ),
            );
        }
        let _render_slot = match self.render_jobs.acquire_render_slot().await {
            Ok(permit) => permit,
            Err(code) => return Self::response_error(code, "render capacity is unavailable"),
        };
        let output_relative_path = format!("exports/{}", input.output_name);
        let engine = QiCutRenderEngine::from_environment();
        match engine
            .export_sequence_with_options(
                &self.store,
                &project,
                &input.sequence_id,
                &output_relative_path,
                input.overwrite,
                QiCutRenderOptions {
                    alpha: input.alpha,
                    scale: input.scale,
                    four_k: input.four_k,
                    from_us: input.from_us,
                    to_us: input.to_us,
                    motion_blur: input.motion_blur,
                    samples: input.samples,
                    shutter: input.shutter,
                    loudness_lufs: input.loudness_lufs,
                },
            )
            .await
        {
            Ok(result) => Self::response_ok(result),
            Err(error) => Self::response_error(error.code(), error.to_string()),
        }
    }

    #[tool(
        name = "render.start",
        description = "Start a durable asynchronous H.264/AAC MP4 export, or lossless QTRLE/ARGB alpha-capable MOV export when alpha is true, from the supplied immutable project revision. Set four_k=true for 3840-pixel-wide output or scale to a factor from 0.1 through 8; an explicit scale takes precedence. Set both from_us and to_us to export the timeline interval [from_us, to_us). Set motion_blur=true for temporal supersampling (8 samples by default), or configure samples from 1 to 64 and shutter from 0 to 1 frame. Set loudness_lufs from -70 to -5 to normalize the mix and include EBU R128 measurements. Jobs enter the durable FIFO queue and at most two exports render concurrently. Use render.get/list to track progress and render.cancel to stop a job. The pinned project snapshot and progress are stored in QiCut-Render-Jobs.json."
    )]
    async fn render_start(
        &self,
        Parameters(input): Parameters<QiCutRenderInput>,
    ) -> Json<QiCutToolResponse> {
        let project = match self.project_for(&input.project_id) {
            Ok(project) => project,
            Err(message) => return Self::response_error("PROJECT_ACCESS_ERROR", message),
        };
        if project.revision != input.expected_revision {
            return Self::response_error(
                "REVISION_CONFLICT",
                format!(
                    "expected revision {}, actual {}",
                    input.expected_revision, project.revision
                ),
            );
        }
        if !project
            .sequences
            .iter()
            .any(|sequence| sequence.id == input.sequence_id)
        {
            return Self::response_error("SEQUENCE_NOT_FOUND", "sequence_id was not found");
        }
        if !qicut_render_range_input_is_valid(input.from_us, input.to_us) {
            return Self::response_error(
                "INVALID_TIME_RANGE",
                "from_us and to_us must be supplied together, with from_us less than to_us",
            );
        }
        if input
            .samples
            .is_some_and(|samples| !(1..=64).contains(&samples))
            || input
                .shutter
                .is_some_and(|shutter| !shutter.is_finite() || !(0.0..=1.0).contains(&shutter))
        {
            return Self::response_error(
                "INVALID_MOTION_BLUR",
                "samples must be 1 through 64 and shutter must be between 0 and 1",
            );
        }
        let output_relative_path = format!("exports/{}", input.output_name);
        let output_path = match self.store.resolve_export_path(&output_relative_path) {
            Ok(path) => path,
            Err(error) => return Self::response_error(error.code(), error.to_string()),
        };
        let output_extension_valid = if input.alpha {
            input.output_name.to_ascii_lowercase().ends_with(".mov")
        } else {
            input.output_name.to_ascii_lowercase().ends_with(".mp4")
        };
        if !output_extension_valid {
            return Self::response_error(
                "INVALID_VIDEO_OUTPUT",
                "standard render jobs require .mp4; alpha render jobs require .mov",
            );
        }
        if output_path.exists() && !input.overwrite {
            return Self::response_error(
                "OUTPUT_EXISTS",
                format!("output already exists: {}", output_path.display()),
            );
        }
        let render_options = QiCutRenderOptions {
            alpha: input.alpha,
            scale: input.scale,
            four_k: input.four_k,
            from_us: input.from_us,
            to_us: input.to_us,
            motion_blur: input.motion_blur,
            samples: input.samples,
            shutter: input.shutter,
            loudness_lufs: input.loudness_lufs,
        };
        let job_id = qicut_new_render_job_id();
        let progress = Arc::new(AtomicU8::new(0));
        let now = qicut_unix_time_ms();
        let snapshot = QiCutRenderJobSnapshot {
            job_id: job_id.clone(),
            queue_order: 0,
            batch_id: None,
            project_id: project.project_id.clone(),
            project_revision: project.revision,
            sequence_id: input.sequence_id.clone(),
            output_relative_path: output_relative_path.clone(),
            status: "queued".to_owned(),
            progress_percent: 0,
            created_at_unix_ms: now,
            updated_at_unix_ms: now,
            result: None,
            error: None,
        };
        let recovery = QiCutRenderJobRecovery {
            project: Arc::new(project.clone()),
            sequence_id: input.sequence_id,
            output_relative_path,
            render: render_options,
            overwrite: input.overwrite,
        };
        if let Err(code) = self.render_jobs.register(snapshot, recovery, progress) {
            return Self::response_error(
                code,
                if code == "JOB_LIMIT_REACHED" {
                    format!(
                        "the project can retain at most {QICUT_RENDER_JOB_RETAIN_LIMIT} render jobs"
                    )
                } else {
                    "render job could not be durably recorded".to_owned()
                },
            );
        }
        let project_id = project.project_id.clone();
        if let Err(code) = qicut_schedule_render_tasks(self.render_jobs.clone(), self.store.clone())
        {
            return Self::response_error(
                code,
                "render job was recorded but the durable queue could not be scheduled",
            );
        }
        match self.render_jobs.get(&project_id, &job_id) {
            Ok(snapshot) => Self::response_ok(snapshot),
            Err(code) => Self::response_error(code, "render job was not found after it was queued"),
        }
    }

    #[tool(
        name = "render.start_preset",
        description = "Start a durable asynchronous render using the selected saved export preset exactly. Supply the output filename, sequence and expected project revision per render; all render settings come from the preset."
    )]
    async fn render_start_preset(
        &self,
        Parameters(input): Parameters<QiCutRenderStartPresetInput>,
    ) -> Json<QiCutToolResponse> {
        if let Err(message) = self.project_for(&input.project_id) {
            return Self::response_error("PROJECT_ACCESS_ERROR", message);
        }
        let preset = match self
            .render_jobs
            .get_preset(&input.project_id, &input.preset_id)
        {
            Ok(preset) => preset,
            Err(code) => return Self::response_error(code, "export preset was not found"),
        };
        let render = preset.render;
        self.render_start(Parameters(QiCutRenderInput {
            project_id: input.project_id,
            expected_revision: input.expected_revision,
            sequence_id: input.sequence_id,
            output_name: input.output_name,
            overwrite: input.overwrite,
            alpha: render.alpha,
            four_k: render.four_k,
            scale: render.scale,
            from_us: render.from_us,
            to_us: render.to_us,
            motion_blur: render.motion_blur,
            samples: render.samples,
            shutter: render.shutter,
            loudness_lufs: render.loudness_lufs,
        }))
        .await
    }

    #[tool(
        name = "render.batch.start",
        description = "Atomically validate and queue 1–20 asynchronous outputs, each using a saved export preset. Jobs are durably recorded together, share the supplied immutable project revision, and run FIFO with at most two renders at once. Use render.batch.get for aggregate status or render.batch.cancel to stop remaining work."
    )]
    fn render_batch_start(
        &self,
        Parameters(input): Parameters<QiCutRenderBatchStartInput>,
    ) -> Json<QiCutToolResponse> {
        let project = match self.project_for(&input.project_id) {
            Ok(project) => project,
            Err(message) => return Self::response_error("PROJECT_ACCESS_ERROR", message),
        };
        if project.revision != input.expected_revision {
            return Self::response_error(
                "REVISION_CONFLICT",
                format!(
                    "expected revision {}, actual {}",
                    input.expected_revision, project.revision
                ),
            );
        }
        if input.items.is_empty() || input.items.len() > 20 {
            return Self::response_error(
                "INVALID_BATCH",
                "a render batch must contain between 1 and 20 output items",
            );
        }
        let Some(sequence) = project
            .sequences
            .iter()
            .find(|sequence| sequence.id == input.sequence_id)
        else {
            return Self::response_error("SEQUENCE_NOT_FOUND", "sequence_id was not found");
        };
        let sequence_duration_us = sequence
            .tracks
            .iter()
            .flat_map(|track| {
                track
                    .clips
                    .iter()
                    .filter_map(|clip| {
                        clip.timeline_duration_us()
                            .map(|duration| clip.start_us.saturating_add(duration))
                    })
                    .chain(track.captions.iter().map(|caption| caption.end_us))
            })
            .max()
            .unwrap_or(0);
        let batch_id = format!("batch_{}", qicut_new_render_job_id());
        let created_at = qicut_unix_time_ms();
        let preset_ids = input
            .items
            .iter()
            .map(|item| item.preset_id.clone())
            .collect::<Vec<_>>();
        let presets = match self.render_jobs.get_presets(&input.project_id, &preset_ids) {
            Ok(presets) => presets,
            Err(code) => {
                return Self::response_error(code, "one or more export presets were not found");
            }
        };
        let mut output_paths = HashSet::new();
        let mut registrations: Vec<QiCutRenderJobRegistration> =
            Vec::with_capacity(input.items.len());
        for (item, preset) in input.items.into_iter().zip(presets) {
            let render = preset.render;
            if !qicut_render_range_input_is_valid(render.from_us, render.to_us)
                || render
                    .to_us
                    .is_some_and(|to_us| to_us > sequence_duration_us)
            {
                return Self::response_error(
                    "INVALID_TIME_RANGE",
                    format!("preset {} has a range outside the sequence", item.preset_id),
                );
            }
            let output_extension_valid = if render.alpha {
                item.output_name.to_ascii_lowercase().ends_with(".mov")
            } else {
                item.output_name.to_ascii_lowercase().ends_with(".mp4")
            };
            if !output_extension_valid {
                return Self::response_error(
                    "INVALID_VIDEO_OUTPUT",
                    format!("output extension does not match preset {}", item.preset_id),
                );
            }
            let output_relative_path = format!("exports/{}", item.output_name);
            let output_path = match self.store.resolve_export_path(&output_relative_path) {
                Ok(path) => path,
                Err(error) => return Self::response_error(error.code(), error.to_string()),
            };
            let path_key = output_path.to_string_lossy().to_lowercase();
            if !output_paths.insert(path_key) {
                return Self::response_error(
                    "DUPLICATE_OUTPUT",
                    format!("batch output path is repeated: {}", item.output_name),
                );
            }
            if output_path.exists() && !item.overwrite {
                return Self::response_error(
                    "OUTPUT_EXISTS",
                    format!("output already exists: {}", output_path.display()),
                );
            }
            let job_id = qicut_new_render_job_id();
            let now = created_at;
            let snapshot = QiCutRenderJobSnapshot {
                job_id,
                queue_order: 0,
                batch_id: Some(batch_id.clone()),
                project_id: project.project_id.clone(),
                project_revision: project.revision,
                sequence_id: input.sequence_id.clone(),
                output_relative_path: output_relative_path.clone(),
                status: "queued".to_owned(),
                progress_percent: 0,
                created_at_unix_ms: now,
                updated_at_unix_ms: now,
                result: None,
                error: None,
            };
            let recovery = QiCutRenderJobRecovery {
                project: Arc::new(project.clone()),
                sequence_id: input.sequence_id.clone(),
                output_relative_path,
                render,
                overwrite: item.overwrite,
            };
            registrations.push((snapshot, recovery, Arc::new(AtomicU8::new(0))));
        }
        if let Err(code) = self.render_jobs.register_batch(registrations) {
            return Self::response_error(
                code,
                if code == "JOB_LIMIT_REACHED" {
                    format!(
                        "the project cannot retain more than {QICUT_RENDER_JOB_RETAIN_LIMIT} render jobs"
                    )
                } else {
                    "render batch could not be durably recorded".to_owned()
                },
            );
        }
        if let Err(code) = qicut_schedule_render_tasks(self.render_jobs.clone(), self.store.clone())
        {
            return Self::response_error(
                code,
                format!(
                    "batch {batch_id} was recorded but the render queue could not be scheduled"
                ),
            );
        }
        match self.render_jobs.list_batch(&input.project_id, &batch_id) {
            Ok(jobs) => Self::response_ok(qicut_render_batch_value(&batch_id, jobs)),
            Err(code) => {
                Self::response_error(code, "render batch was not found after registration")
            }
        }
    }

    #[tool(
        name = "render.batch.get",
        description = "Read aggregate progress and every retained render job belonging to one batch. Jobs remain individually resumable through render.resume after interruption or failure."
    )]
    fn render_batch_get(
        &self,
        Parameters(input): Parameters<QiCutRenderBatchInput>,
    ) -> Json<QiCutToolResponse> {
        if let Err(message) = self.project_for(&input.project_id) {
            return Self::response_error("PROJECT_ACCESS_ERROR", message);
        }
        if let Err(code) = qicut_schedule_render_tasks(self.render_jobs.clone(), self.store.clone())
        {
            return Self::response_error(code, "render queue could not be scheduled");
        }
        match self
            .render_jobs
            .list_batch(&input.project_id, &input.batch_id)
        {
            Ok(jobs) => Self::response_ok(qicut_render_batch_value(&input.batch_id, jobs)),
            Err(code) => Self::response_error(code, "render batch was not found or is unavailable"),
        }
    }

    #[tool(
        name = "render.batch.cancel",
        description = "Cancel every queued or rendering job in a batch, discarding active temporary outputs. Jobs already completed remain available in the batch record."
    )]
    fn render_batch_cancel(
        &self,
        Parameters(input): Parameters<QiCutRenderBatchInput>,
    ) -> Json<QiCutToolResponse> {
        if let Err(message) = self.project_for(&input.project_id) {
            return Self::response_error("PROJECT_ACCESS_ERROR", message);
        }
        match self
            .render_jobs
            .cancel_batch(&input.project_id, &input.batch_id)
        {
            Ok(_) => {
                if let Err(code) =
                    qicut_schedule_render_tasks(self.render_jobs.clone(), self.store.clone())
                {
                    return Self::response_error(
                        code,
                        "batch was cancelled but the render queue could not be scheduled",
                    );
                }
                match self
                    .render_jobs
                    .list_batch(&input.project_id, &input.batch_id)
                {
                    Ok(jobs) => Self::response_ok(qicut_render_batch_value(&input.batch_id, jobs)),
                    Err(code) => {
                        Self::response_error(code, "render batch was not found after cancellation")
                    }
                }
            }
            Err(code) => {
                Self::response_error(code, "render batch is not cancellable or was not found")
            }
        }
    }

    #[tool(
        name = "render.get",
        description = "Read a durable render job's status, progress, pinned project revision, result, or error. Job records survive MCP restarts; interrupted, failed, and cancelled jobs can be resumed from their saved project snapshot."
    )]
    fn render_get(
        &self,
        Parameters(input): Parameters<QiCutRenderJobInput>,
    ) -> Json<QiCutToolResponse> {
        if let Err(message) = self.project_for(&input.project_id) {
            return Self::response_error("PROJECT_ACCESS_ERROR", message);
        }
        if let Err(code) = qicut_schedule_render_tasks(self.render_jobs.clone(), self.store.clone())
        {
            return Self::response_error(code, "render queue could not be scheduled");
        }
        match self.render_jobs.get(&input.project_id, &input.job_id) {
            Ok(snapshot) => Self::response_ok(snapshot),
            Err(code) => Self::response_error(code, "render job was not found or is unavailable"),
        }
    }

    #[tool(
        name = "render.list",
        description = "List this project's retained render jobs, newest last, including interrupted jobs discovered after an MCP restart."
    )]
    fn render_list(
        &self,
        Parameters(input): Parameters<QiCutRenderJobListInput>,
    ) -> Json<QiCutToolResponse> {
        if let Err(message) = self.project_for(&input.project_id) {
            return Self::response_error("PROJECT_ACCESS_ERROR", message);
        }
        if let Err(code) = qicut_schedule_render_tasks(self.render_jobs.clone(), self.store.clone())
        {
            return Self::response_error(code, "render queue could not be scheduled");
        }
        match self.render_jobs.list(&input.project_id) {
            Ok(jobs) => Self::response_ok(jobs),
            Err(code) => Self::response_error(code, "render job history is unavailable"),
        }
    }

    #[tool(
        name = "render.resume",
        description = "Resume an interrupted, failed, or cancelled render by rerunning it from the job's pinned QiCut project snapshot and saved export settings. Supply overwrite=true only when replacing an existing output is intended."
    )]
    fn render_resume(
        &self,
        Parameters(input): Parameters<QiCutRenderResumeInput>,
    ) -> Json<QiCutToolResponse> {
        if let Err(message) = self.project_for(&input.project_id) {
            return Self::response_error("PROJECT_ACCESS_ERROR", message);
        }
        let prior = match self.render_jobs.get(&input.project_id, &input.job_id) {
            Ok(snapshot) => snapshot,
            Err(code) => return Self::response_error(code, "render job was not found"),
        };
        let output_path = match self.store.resolve_export_path(&prior.output_relative_path) {
            Ok(path) => path,
            Err(error) => return Self::response_error(error.code(), error.to_string()),
        };
        if output_path.exists() && !input.overwrite {
            return Self::response_error(
                "OUTPUT_EXISTS",
                format!("output already exists: {}", output_path.display()),
            );
        }
        let (snapshot, recovery, progress) =
            match self
                .render_jobs
                .resume(&input.project_id, &input.job_id, input.overwrite)
            {
                Ok(resume) => resume,
                Err(code) => {
                    return Self::response_error(
                        code,
                        "render job is not resumable or history is unavailable",
                    );
                }
            };
        let _ = (snapshot, recovery, progress);
        if let Err(code) = qicut_schedule_render_tasks(self.render_jobs.clone(), self.store.clone())
        {
            return Self::response_error(
                code,
                "resumed render was queued but the queue could not be scheduled",
            );
        }
        match self.render_jobs.get(&input.project_id, &input.job_id) {
            Ok(snapshot) => Self::response_ok(snapshot),
            Err(code) => Self::response_error(code, "render job was not found after resume"),
        }
    }

    #[tool(
        name = "render.cancel",
        description = "Cancel a queued or running render job. The temporary output is discarded; completed jobs cannot be cancelled."
    )]
    fn render_cancel(
        &self,
        Parameters(input): Parameters<QiCutRenderJobInput>,
    ) -> Json<QiCutToolResponse> {
        if let Err(message) = self.project_for(&input.project_id) {
            return Self::response_error("PROJECT_ACCESS_ERROR", message);
        }
        match self.render_jobs.cancel(&input.project_id, &input.job_id) {
            Ok(snapshot) => {
                if let Err(code) =
                    qicut_schedule_render_tasks(self.render_jobs.clone(), self.store.clone())
                {
                    return Self::response_error(
                        code,
                        "render was cancelled but the queue could not be scheduled",
                    );
                }
                Self::response_ok(snapshot)
            }
            Err(code) => {
                Self::response_error(code, "render job is not cancellable or was not found")
            }
        }
    }

    #[tool(
        name = "asset.register",
        description = "Register an existing media file under the project directory so clips can reference it. Paths that escape the project, including through symlinks, are rejected. This does not copy, probe, or transcode the media."
    )]
    async fn asset_register(
        &self,
        Parameters(input): Parameters<QiCutAssetRegisterInput>,
    ) -> Json<QiCutToolResponse> {
        if let Err(message) = self.project_for(&input.project_id) {
            return Self::response_error("PROJECT_ACCESS_ERROR", message);
        }
        let command = QiCutEditCommand::RegisterAsset {
            asset: QiCutAsset {
                id: input.asset_id,
                relative_path: input.relative_path,
                kind: input.kind,
                duration_us: input.duration_us,
                provenance: None,
            },
        };
        let store = self.store.clone();
        match tokio::task::spawn_blocking(move || {
            store.apply(&input.operation_id, input.expected_revision, command)
        })
        .await
        {
            Ok(Ok(result)) => Self::response_ok(result),
            Ok(Err(error)) => Self::response_error(error.code(), error.to_string()),
            Err(error) => Self::response_error("INTERNAL", error.to_string()),
        }
    }

    #[tool(
        name = "clip.add",
        description = "Add an asset or composition clip to a sequence track. Optional audio_pan ranges from -1 (left) through 0 (center) to 1 (right). Requires the current expected_revision and a unique operation_id. All time values are integer microseconds."
    )]
    async fn clip_add(
        &self,
        Parameters(input): Parameters<QiCutClipAddInput>,
    ) -> Json<QiCutToolResponse> {
        if let Err(message) = self.project_for(&input.project_id) {
            return Self::response_error("PROJECT_ACCESS_ERROR", message);
        }
        let command = QiCutEditCommand::AddClip {
            sequence_id: input.sequence_id,
            track_id: input.track_id,
            clip: QiCutClip {
                id: input.clip_id,
                source: input.source,
                start_us: input.start_us,
                source_in_us: input.source_in_us,
                source_out_us: input.source_out_us,
                playback_rate: input.playback_rate,
                enabled: input.enabled,
                audio_gain: input.audio_gain,
                audio_pan: input.audio_pan,
                audio_fade_in_us: 0,
                audio_fade_out_us: 0,
                audio_fade_origin_duration_us: 0,
                audio_fade_offset_us: 0,
                visual_fade_in_us: 0,
                visual_fade_out_us: 0,
                visual_fade_origin_duration_us: 0,
                visual_fade_offset_us: 0,
                visual: input.visual,
                animations: Vec::new(),
                animation_offset_us: 0,
            },
        };
        let store = self.store.clone();
        match tokio::task::spawn_blocking(move || {
            store.apply(&input.operation_id, input.expected_revision, command)
        })
        .await
        {
            Ok(Ok(result)) => Self::response_ok(result),
            Ok(Err(error)) => Self::response_error(error.code(), error.to_string()),
            Err(error) => Self::response_error("INTERNAL", error.to_string()),
        }
    }

    #[tool(
        name = "clip.trim",
        description = "Set a clip's source in/out range. The clip stays at its current timeline start. Uses optimistic revision checking."
    )]
    async fn clip_trim(
        &self,
        Parameters(input): Parameters<QiCutClipTrimInput>,
    ) -> Json<QiCutToolResponse> {
        if let Err(message) = self.project_for(&input.project_id) {
            return Self::response_error("PROJECT_ACCESS_ERROR", message);
        }
        let command = QiCutEditCommand::TrimClip {
            clip_id: input.clip_id,
            source_in_us: input.source_in_us,
            source_out_us: input.source_out_us,
        };
        let store = self.store.clone();
        match tokio::task::spawn_blocking(move || {
            store.apply(&input.operation_id, input.expected_revision, command)
        })
        .await
        {
            Ok(Ok(result)) => Self::response_ok(result),
            Ok(Err(error)) => Self::response_error(error.code(), error.to_string()),
            Err(error) => Self::response_error("INTERNAL", error.to_string()),
        }
    }

    #[tool(
        name = "clip.trim_start",
        description = "Set a clip's source in point while keeping its timeline end fixed; the clip may extend earlier when source media exists. The operation adjusts animation and audio-fade offsets. Uses optimistic revision checking."
    )]
    async fn clip_trim_start(
        &self,
        Parameters(input): Parameters<QiCutClipTrimStartInput>,
    ) -> Json<QiCutToolResponse> {
        if let Err(message) = self.project_for(&input.project_id) {
            return Self::response_error("PROJECT_ACCESS_ERROR", message);
        }
        let command = QiCutEditCommand::TrimClipStart {
            clip_id: input.clip_id,
            source_in_us: input.source_in_us,
        };
        let store = self.store.clone();
        match tokio::task::spawn_blocking(move || {
            store.apply(&input.operation_id, input.expected_revision, command)
        })
        .await
        {
            Ok(Ok(result)) => Self::response_ok(result),
            Ok(Err(error)) => Self::response_error(error.code(), error.to_string()),
            Err(error) => Self::response_error("INTERNAL", error.to_string()),
        }
    }

    #[tool(
        name = "clip.set_playback_rate",
        description = "Set a timeline clip's playback rate using a positive rational number from 0.1× through 100×. The clip keeps its source range and timeline start; its timeline duration, clip keyframe timing, and fade envelope are updated as one undoable revision. Audio tempo processing preserves pitch during render."
    )]
    async fn clip_set_playback_rate(
        &self,
        Parameters(input): Parameters<QiCutClipPlaybackRateInput>,
    ) -> Json<QiCutToolResponse> {
        if let Err(message) = self.project_for(&input.project_id) {
            return Self::response_error("PROJECT_ACCESS_ERROR", message);
        }
        let command = QiCutEditCommand::SetClipPlaybackRate {
            clip_id: input.clip_id,
            playback_rate: input.playback_rate,
        };
        let store = self.store.clone();
        match tokio::task::spawn_blocking(move || {
            store.apply(&input.operation_id, input.expected_revision, command)
        })
        .await
        {
            Ok(Ok(result)) => Self::response_ok(result),
            Ok(Err(error)) => Self::response_error(error.code(), error.to_string()),
            Err(error) => Self::response_error("INTERNAL", error.to_string()),
        }
    }

    #[tool(
        name = "clip.move",
        description = "Move a clip to a new timeline start in integer microseconds. Set snap=true to snap either clip edge to nearby clip or caption boundaries; tolerance defaults to 50000 microseconds and cannot exceed 1000000. Use timeline.inspect to confirm the resulting time. Uses optimistic revision checking."
    )]
    async fn clip_move(
        &self,
        Parameters(input): Parameters<QiCutClipMoveInput>,
    ) -> Json<QiCutToolResponse> {
        if let Err(message) = self.project_for(&input.project_id) {
            return Self::response_error("PROJECT_ACCESS_ERROR", message);
        }
        let requested_start_us = input.start_us;
        let snap_requested = input.snap;
        let command = if input.snap {
            let tolerance_us = input.snap_tolerance_us.unwrap_or(50_000);
            if tolerance_us > 1_000_000 {
                return Self::response_error(
                    "INVALID_SNAP_TOLERANCE",
                    "snap_tolerance_us cannot exceed 1000000",
                );
            }
            QiCutEditCommand::MoveClipSnapped {
                clip_id: input.clip_id.clone(),
                start_us: input.start_us,
                tolerance_us,
            }
        } else {
            QiCutEditCommand::MoveClip {
                clip_id: input.clip_id.clone(),
                start_us: input.start_us,
            }
        };
        let store = self.store.clone();
        match tokio::task::spawn_blocking(move || {
            store.apply(&input.operation_id, input.expected_revision, command)
        })
        .await
        {
            Ok(Ok(result)) => Self::response_ok(json!({
                "mutation": result,
                "requested_start_us": requested_start_us,
                "snap_requested": snap_requested,
                "position_confirmation_tool": "timeline.inspect"
            })),
            Ok(Err(error)) => Self::response_error(error.code(), error.to_string()),
            Err(error) => Self::response_error("INTERNAL", error.to_string()),
        }
    }

    #[tool(
        name = "clip.split",
        description = "Split a clip at a timeline time in integer microseconds. The split must be inside the clip and map exactly to an integral source microsecond at the clip playback rate. Supply a unique ID for the right-hand clip."
    )]
    async fn clip_split(
        &self,
        Parameters(input): Parameters<QiCutClipSplitInput>,
    ) -> Json<QiCutToolResponse> {
        if let Err(message) = self.project_for(&input.project_id) {
            return Self::response_error("PROJECT_ACCESS_ERROR", message);
        }
        let command = QiCutEditCommand::SplitClip {
            clip_id: input.clip_id,
            split_at_us: input.split_at_us,
            right_clip_id: input.right_clip_id,
        };
        let store = self.store.clone();
        match tokio::task::spawn_blocking(move || {
            store.apply(&input.operation_id, input.expected_revision, command)
        })
        .await
        {
            Ok(Ok(result)) => Self::response_ok(result),
            Ok(Err(error)) => Self::response_error(error.code(), error.to_string()),
            Err(error) => Self::response_error("INTERNAL", error.to_string()),
        }
    }

    #[tool(
        name = "clip.delete",
        description = "Delete a clip from its sequence track. Uses optimistic revision checking."
    )]
    async fn clip_delete(
        &self,
        Parameters(input): Parameters<QiCutClipDeleteInput>,
    ) -> Json<QiCutToolResponse> {
        if let Err(message) = self.project_for(&input.project_id) {
            return Self::response_error("PROJECT_ACCESS_ERROR", message);
        }
        let command = QiCutEditCommand::DeleteClip {
            clip_id: input.clip_id,
        };
        let store = self.store.clone();
        match tokio::task::spawn_blocking(move || {
            store.apply(&input.operation_id, input.expected_revision, command)
        })
        .await
        {
            Ok(Ok(result)) => Self::response_ok(result),
            Ok(Err(error)) => Self::response_error(error.code(), error.to_string()),
            Err(error) => Self::response_error("INTERNAL", error.to_string()),
        }
    }

    #[tool(
        name = "clip.duplicate",
        description = "Duplicate a timeline clip with its source range, playback rate, enabled state, gain, visuals, and animation tracks intact. Provide a globally unique ID and a new timeline start in integer microseconds. The edit uses revision checking."
    )]
    async fn clip_duplicate(
        &self,
        Parameters(input): Parameters<QiCutClipDuplicateInput>,
    ) -> Json<QiCutToolResponse> {
        if let Err(message) = self.project_for(&input.project_id) {
            return Self::response_error("PROJECT_ACCESS_ERROR", message);
        }
        let command = QiCutEditCommand::DuplicateClip {
            clip_id: input.clip_id,
            duplicate_clip_id: input.duplicate_clip_id,
            start_us: input.start_us,
        };
        let store = self.store.clone();
        match tokio::task::spawn_blocking(move || {
            store.apply(&input.operation_id, input.expected_revision, command)
        })
        .await
        {
            Ok(Ok(result)) => Self::response_ok(result),
            Ok(Err(error)) => Self::response_error(error.code(), error.to_string()),
            Err(error) => Self::response_error("INTERNAL", error.to_string()),
        }
    }

    #[tool(
        name = "clip.set_visual",
        description = "Set a clip's position, box size, rotation, center-relative 2D anchor offset, opacity, rectangular crop inset, contain/cover/fill behavior, and OpenFilm CSS blend_mode. Anchor x_offset_px/y_offset_px are pixel offsets from the fitted box center. Crop fields are top/right/bottom/left percentages of the fitted clip box and accept -100..100. Position is in sequence pixels, rotation is clockwise degrees, opacity is 0..1, and a missing dimension is inferred from source aspect ratio. Use clip.set_crop or clip.set_anchor to change only that field, clip.set_blend_mode to change only blend_mode, and clip.set_effects to change its color and blur stack without replacing layout."
    )]
    async fn clip_set_visual(
        &self,
        Parameters(input): Parameters<QiCutClipVisualInput>,
    ) -> Json<QiCutToolResponse> {
        if let Err(message) = self.project_for(&input.project_id) {
            return Self::response_error("PROJECT_ACCESS_ERROR", message);
        }
        let command = QiCutEditCommand::SetClipVisual {
            clip_id: input.clip_id,
            visual: input.visual,
        };
        let store = self.store.clone();
        match tokio::task::spawn_blocking(move || {
            store.apply(&input.operation_id, input.expected_revision, command)
        })
        .await
        {
            Ok(Ok(result)) => Self::response_ok(result),
            Ok(Err(error)) => Self::response_error(error.code(), error.to_string()),
            Err(error) => Self::response_error("INTERNAL", error.to_string()),
        }
    }

    #[tool(
        name = "clip.set_crop",
        description = "Set or reset a timeline clip's rectangular inset crop without changing its transform, effects, color, fit, or blend mode. Percentages are relative to the fitted clip box in top/right/bottom/left order; each edge accepts -100..100 and zero on all edges removes the crop. The same crop is applied in preview and export."
    )]
    async fn clip_set_crop(
        &self,
        Parameters(input): Parameters<QiCutClipCropInput>,
    ) -> Json<QiCutToolResponse> {
        if let Err(message) = self.project_for(&input.project_id) {
            return Self::response_error("PROJECT_ACCESS_ERROR", message);
        }
        let command = QiCutEditCommand::SetClipCrop {
            clip_id: input.clip_id,
            crop: input.crop,
        };
        let store = self.store.clone();
        match tokio::task::spawn_blocking(move || {
            store.apply(&input.operation_id, input.expected_revision, command)
        })
        .await
        {
            Ok(Ok(result)) => Self::response_ok(result),
            Ok(Err(error)) => Self::response_error(error.code(), error.to_string()),
            Err(error) => Self::response_error("INTERNAL", error.to_string()),
        }
    }

    #[tool(
        name = "clip.set_anchor",
        description = "Set only a timeline clip's 2D transform anchor offset from the fitted box center. x_offset_px and y_offset_px are stage-pixel offsets; the shared preview/export renderer uses the anchor for static rotation and keyed scale/rotation. Use zero offsets for the box center."
    )]
    async fn clip_set_anchor(
        &self,
        Parameters(input): Parameters<QiCutClipAnchorInput>,
    ) -> Json<QiCutToolResponse> {
        if let Err(message) = self.project_for(&input.project_id) {
            return Self::response_error("PROJECT_ACCESS_ERROR", message);
        }
        let command = QiCutEditCommand::SetClipAnchor {
            clip_id: input.clip_id,
            anchor: input.anchor,
        };
        let store = self.store.clone();
        match tokio::task::spawn_blocking(move || {
            store.apply(&input.operation_id, input.expected_revision, command)
        })
        .await
        {
            Ok(Ok(result)) => Self::response_ok(result),
            Ok(Err(error)) => Self::response_error(error.code(), error.to_string()),
            Err(error) => Self::response_error("INTERNAL", error.to_string()),
        }
    }

    #[tool(
        name = "clip.set_blend_mode",
        description = "Set one timeline clip's OpenFilm CSS blend mode without changing its other visual properties. All 17 modes, including hue, saturation, color, and luminosity, render in the shared preview/export graph."
    )]
    async fn clip_set_blend_mode(
        &self,
        Parameters(input): Parameters<QiCutClipBlendModeInput>,
    ) -> Json<QiCutToolResponse> {
        let project = match self.project_for(&input.project_id) {
            Ok(project) => project,
            Err(message) => return Self::response_error("PROJECT_ACCESS_ERROR", message),
        };
        let Some(clip) = project
            .sequences
            .iter()
            .flat_map(|sequence| &sequence.tracks)
            .flat_map(|track| &track.clips)
            .find(|clip| clip.id == input.clip_id)
        else {
            return Self::response_error("NOT_FOUND", "clip_id was not found");
        };
        let mut visual = clip.visual.clone();
        visual.blend_mode = input.blend_mode;
        let command = QiCutEditCommand::SetClipVisual {
            clip_id: input.clip_id,
            visual,
        };
        let store = self.store.clone();
        match tokio::task::spawn_blocking(move || {
            store.apply(&input.operation_id, input.expected_revision, command)
        })
        .await
        {
            Ok(Ok(result)) => Self::response_ok(result),
            Ok(Err(error)) => Self::response_error(error.code(), error.to_string()),
            Err(error) => Self::response_error("INTERNAL", error.to_string()),
        }
    }

    #[tool(
        name = "clip.set_effects",
        description = "Replace a media clip's ordered typed effect stack (maximum 64 effects) without changing its layout. Supported effects: brightness value -1..1; contrast 0..4; saturation 0..3; gamma 0.1..10; hue degrees -360..360; box_blur radius_px 0..64, also bounded by fitted clip dimensions; gaussian_blur and css_glow sigma_px 0..64. css_glow renders the OpenFilm centered white drop-shadow at 85% alpha and expands the layer by four times sigma on each side, subject to the 16384-pixel layer bound. CSS filter_brightness/filter_contrast factors 0..4, filter_saturation 0..3, filter_grayscale/filter_invert 0..1. rgb_curves contains master/red/green/blue arrays of [x,y] control points, 2..32 each, x and y in 0..1, x strictly increasing with enough float32 precision for an interior fitted midpoint and y nondecreasing, with x endpoints 0 and 1; preview/export sample OpenFilm's monotone RGB spline into a 4096-entry 1D LUT in QiCut's SDR domain. hue_curves contains a curves object with hue_hue, hue_sat, hue_lum, lum_sat, sat_sat, lum_lum, sat_lum, and hue_fx arrays; each has 2..32 [x,y] points, x is strictly increasing in 0..1, gain curves use y 0..4, hue_fx uses -1..1, and diagonal curves use nondecreasing y. At most 56 points across all eight channels and 16 unique hue grades per render are accepted. Rendering ports OpenFilm's OpenColorIO hue spline and log-style HSY math into a 33-cubed 3D LUT in the shared SDR preview/export graph; this is not the full OCIO-managed color pipeline. An empty effects list clears the stack. Preview and export use the same filters."
    )]
    async fn clip_set_effects(
        &self,
        Parameters(input): Parameters<QiCutClipEffectsSetInput>,
    ) -> Json<QiCutToolResponse> {
        if let Err(message) = self.project_for(&input.project_id) {
            return Self::response_error("PROJECT_ACCESS_ERROR", message);
        }
        let command = QiCutEditCommand::SetClipEffects {
            clip_id: input.clip_id,
            effects: input.effects,
        };
        let store = self.store.clone();
        match tokio::task::spawn_blocking(move || {
            store.apply(&input.operation_id, input.expected_revision, command)
        })
        .await
        {
            Ok(Ok(result)) => Self::response_ok(result),
            Ok(Err(error)) => Self::response_error(error.code(), error.to_string()),
            Err(error) => Self::response_error("INTERNAL", error.to_string()),
        }
    }

    #[tool(
        name = "clip.set_color_adjust",
        description = "Replace a clip's seven basic OpenFilm-style color values in one undoable edit: temperature/tint/contrast/highlights/shadows/saturation use -100..100, exposure uses -4..4 stops, and zero is neutral. QiCut applies the same SDR FFmpeg approximation in preview and export; this is not yet colorimetrically identical to OpenFilm's ACEScct/OCIO pipeline."
    )]
    async fn clip_set_color_adjust(
        &self,
        Parameters(input): Parameters<QiCutClipColorAdjustSetInput>,
    ) -> Json<QiCutToolResponse> {
        if let Err(message) = self.project_for(&input.project_id) {
            return Self::response_error("PROJECT_ACCESS_ERROR", message);
        }
        let command = QiCutEditCommand::SetClipColorAdjust {
            clip_id: input.clip_id,
            color_adjust: input.color_adjust,
        };
        let store = self.store.clone();
        match tokio::task::spawn_blocking(move || {
            store.apply(&input.operation_id, input.expected_revision, command)
        })
        .await
        {
            Ok(Ok(result)) => Self::response_ok(result),
            Ok(Err(error)) => Self::response_error(error.code(), error.to_string()),
            Err(error) => Self::response_error("INTERNAL", error.to_string()),
        }
    }

    #[tool(
        name = "clip.set_color_wheels",
        description = "Replace a video/overlay clip's OpenFilm-style color wheels in one undoable edit. Provide shadows, midtones, and highlights; each zone has red, green, blue, and master gains. Neutral is 1.0. Shadows/highlights accept 0.2..1.8 and midtones accept 0.1..1.9. Preview and export share a 4096-entry 1D LUT port of OpenFilm's GradingTone ACEScct math, converted through QiCut's SDR sRGB domain; this is not the full OCIO-managed OpenFilm color pipeline."
    )]
    async fn clip_set_color_wheels(
        &self,
        Parameters(input): Parameters<QiCutClipColorWheelsSetInput>,
    ) -> Json<QiCutToolResponse> {
        if let Err(message) = self.project_for(&input.project_id) {
            return Self::response_error("PROJECT_ACCESS_ERROR", message);
        }
        let command = QiCutEditCommand::SetClipColorWheels {
            clip_id: input.clip_id,
            color_wheels: input.color_wheels,
        };
        let store = self.store.clone();
        match tokio::task::spawn_blocking(move || {
            store.apply(&input.operation_id, input.expected_revision, command)
        })
        .await
        {
            Ok(Ok(result)) => Self::response_ok(result),
            Ok(Err(error)) => Self::response_error(error.code(), error.to_string()),
            Err(error) => Self::response_error("INTERNAL", error.to_string()),
        }
    }

    #[tool(
        name = "clip.copy_color_adjust",
        description = "Copy only the seven basic color-adjustment values from one video/overlay clip to up to 1024 other video/overlay clips in one undoable project transaction. Targets on locked tracks, duplicate targets, the source-only target list, and unknown clips are rejected. This does not copy typed effects, LUTs, shared grade layers, or other visual properties."
    )]
    async fn clip_copy_color_adjust(
        &self,
        Parameters(input): Parameters<QiCutClipColorAdjustCopyInput>,
    ) -> Json<QiCutToolResponse> {
        if let Err(message) = self.project_for(&input.project_id) {
            return Self::response_error("PROJECT_ACCESS_ERROR", message);
        }
        let command = QiCutEditCommand::CopyClipColorAdjust {
            source_clip_id: input.source_clip_id,
            target_clip_ids: input.target_clip_ids,
        };
        let store = self.store.clone();
        match tokio::task::spawn_blocking(move || {
            store.apply(&input.operation_id, input.expected_revision, command)
        })
        .await
        {
            Ok(Ok(result)) => Self::response_ok(result),
            Ok(Err(error)) => Self::response_error(error.code(), error.to_string()),
            Err(error) => Self::response_error("INTERNAL", error.to_string()),
        }
    }

    #[tool(
        name = "clip.set_keyframes",
        description = "Replace one timeline clip's position, scale, anchor, rotation_deg, opacity, or CSS filter keyframes. Times are integer microseconds relative to the clip's original local timeline and survive exact-boundary splits. Linear, Hold, and Bezier keyframes are rendered in frame preview and export. Position, scale, and anchor use vector2 values; rotation_deg, opacity, filter_brightness (0..4), filter_contrast (0..4), filter_saturation (0..3), filter_hue_deg (-36000..36000), filter_grayscale (0..1), filter_invert (0..1), filter_blur_px (0..64 px), and filter_glow_px (0..64 px) use scalar values. Blur and glow are sampled at the render frame rate. Anchor values are x,y pixel offsets from the fitted box center and are bounded to ±65536 px."
    )]
    async fn clip_set_keyframes(
        &self,
        Parameters(input): Parameters<QiCutClipKeyframesSetInput>,
    ) -> Json<QiCutToolResponse> {
        if let Err(message) = self.project_for(&input.project_id) {
            return Self::response_error("PROJECT_ACCESS_ERROR", message);
        }
        let command = QiCutEditCommand::SetClipKeyframes {
            clip_id: input.clip_id,
            property: input.property,
            keyframes: input.keyframes,
        };
        let store = self.store.clone();
        match tokio::task::spawn_blocking(move || {
            store.apply(&input.operation_id, input.expected_revision, command)
        })
        .await
        {
            Ok(Ok(result)) => Self::response_ok(result),
            Ok(Err(error)) => Self::response_error(error.code(), error.to_string()),
            Err(error) => Self::response_error("INTERNAL", error.to_string()),
        }
    }

    #[tool(
        name = "clip.set_state",
        description = "Enable/disable a clip, set its linear audio gain (0..100), and/or set stereo audio pan (-1 left, 0 center, 1 right). Disabled clips remain in the timeline and still determine sequence duration. Locked tracks reject this change."
    )]
    async fn clip_set_state(
        &self,
        Parameters(input): Parameters<QiCutClipStateInput>,
    ) -> Json<QiCutToolResponse> {
        if let Err(message) = self.project_for(&input.project_id) {
            return Self::response_error("PROJECT_ACCESS_ERROR", message);
        }
        let command = QiCutEditCommand::SetClipState {
            clip_id: input.clip_id,
            enabled: input.enabled,
            audio_gain: input.audio_gain,
            audio_pan: input.audio_pan,
        };
        let store = self.store.clone();
        match tokio::task::spawn_blocking(move || {
            store.apply(&input.operation_id, input.expected_revision, command)
        })
        .await
        {
            Ok(Ok(result)) => Self::response_ok(result),
            Ok(Err(error)) => Self::response_error(error.code(), error.to_string()),
            Err(error) => Self::response_error("INTERNAL", error.to_string()),
        }
    }

    #[tool(
        name = "clip.set_audio_fades",
        description = "Set audio fade-in and fade-out durations in timeline microseconds. Each fade must fit within the clip's timeline duration after playback-rate conversion."
    )]
    async fn clip_set_audio_fades(
        &self,
        Parameters(input): Parameters<QiCutClipAudioFadesInput>,
    ) -> Json<QiCutToolResponse> {
        if let Err(message) = self.project_for(&input.project_id) {
            return Self::response_error("PROJECT_ACCESS_ERROR", message);
        }
        let command = QiCutEditCommand::SetClipAudioFades {
            clip_id: input.clip_id,
            fade_in_us: input.fade_in_us,
            fade_out_us: input.fade_out_us,
        };
        let store = self.store.clone();
        match tokio::task::spawn_blocking(move || {
            store.apply(&input.operation_id, input.expected_revision, command)
        })
        .await
        {
            Ok(Ok(result)) => Self::response_ok(result),
            Ok(Err(error)) => Self::response_error(error.code(), error.to_string()),
            Err(error) => Self::response_error("INTERNAL", error.to_string()),
        }
    }

    #[tool(
        name = "clip.set_visual_fades",
        description = "Set picture opacity fade-in and fade-out durations in timeline microseconds. Each fade must fit within the clip's timeline duration after playback-rate conversion."
    )]
    async fn clip_set_visual_fades(
        &self,
        Parameters(input): Parameters<QiCutClipVisualFadesInput>,
    ) -> Json<QiCutToolResponse> {
        if let Err(message) = self.project_for(&input.project_id) {
            return Self::response_error("PROJECT_ACCESS_ERROR", message);
        }
        let command = QiCutEditCommand::SetClipVisualFades {
            clip_id: input.clip_id,
            fade_in_us: input.fade_in_us,
            fade_out_us: input.fade_out_us,
        };
        let store = self.store.clone();
        match tokio::task::spawn_blocking(move || {
            store.apply(&input.operation_id, input.expected_revision, command)
        })
        .await
        {
            Ok(Ok(result)) => Self::response_ok(result),
            Ok(Err(error)) => Self::response_error(error.code(), error.to_string()),
            Err(error) => Self::response_error("INTERNAL", error.to_string()),
        }
    }

    #[tool(
        name = "track.set_state",
        description = "Set one or more track states. Disabled tracks are omitted from preview/export, muted audio tracks are not mixed, and locked tracks reject clip edits. Provide at least one state field."
    )]
    async fn track_set_state(
        &self,
        Parameters(input): Parameters<QiCutTrackStateInput>,
    ) -> Json<QiCutToolResponse> {
        if let Err(message) = self.project_for(&input.project_id) {
            return Self::response_error("PROJECT_ACCESS_ERROR", message);
        }
        let command = QiCutEditCommand::SetTrackState {
            track_id: input.track_id,
            enabled: input.enabled,
            muted: input.muted,
            locked: input.locked,
        };
        let store = self.store.clone();
        match tokio::task::spawn_blocking(move || {
            store.apply(&input.operation_id, input.expected_revision, command)
        })
        .await
        {
            Ok(Ok(result)) => Self::response_ok(result),
            Ok(Err(error)) => Self::response_error(error.code(), error.to_string()),
            Err(error) => Self::response_error("INTERNAL", error.to_string()),
        }
    }

    #[tool(
        name = "track.create",
        description = "Create an empty video, audio, overlay, or captions track in a sequence. A unique track_id is required. The optional zero-based index inserts at that position; omit it to append. New tracks start enabled, unmuted, and unlocked."
    )]
    async fn track_create(
        &self,
        Parameters(input): Parameters<QiCutTrackCreateInput>,
    ) -> Json<QiCutToolResponse> {
        if let Err(message) = self.project_for(&input.project_id) {
            return Self::response_error("PROJECT_ACCESS_ERROR", message);
        }
        let command = QiCutEditCommand::CreateTrack {
            sequence_id: input.sequence_id,
            track_id: input.track_id,
            name: input.name,
            kind: input.kind,
            index: input.index,
        };
        let store = self.store.clone();
        match tokio::task::spawn_blocking(move || {
            store.apply(&input.operation_id, input.expected_revision, command)
        })
        .await
        {
            Ok(Ok(result)) => Self::response_ok(result),
            Ok(Err(error)) => Self::response_error(error.code(), error.to_string()),
            Err(error) => Self::response_error("INTERNAL", error.to_string()),
        }
    }

    #[tool(
        name = "track.delete",
        description = "Remove an empty track from a sequence. Non-empty tracks must have their clips moved or deleted first, and every sequence must retain at least one track."
    )]
    async fn track_delete(
        &self,
        Parameters(input): Parameters<QiCutTrackDeleteInput>,
    ) -> Json<QiCutToolResponse> {
        if let Err(message) = self.project_for(&input.project_id) {
            return Self::response_error("PROJECT_ACCESS_ERROR", message);
        }
        let command = QiCutEditCommand::DeleteTrack {
            sequence_id: input.sequence_id,
            track_id: input.track_id,
        };
        let store = self.store.clone();
        match tokio::task::spawn_blocking(move || {
            store.apply(&input.operation_id, input.expected_revision, command)
        })
        .await
        {
            Ok(Ok(result)) => Self::response_ok(result),
            Ok(Err(error)) => Self::response_error(error.code(), error.to_string()),
            Err(error) => Self::response_error("INTERNAL", error.to_string()),
        }
    }

    #[tool(
        name = "track.move",
        description = "Reorder a track within its sequence using a zero-based destination index. Track order controls the native timeline lane order and visual stacking order; it does not change clip times."
    )]
    async fn track_move(
        &self,
        Parameters(input): Parameters<QiCutTrackMoveInput>,
    ) -> Json<QiCutToolResponse> {
        if let Err(message) = self.project_for(&input.project_id) {
            return Self::response_error("PROJECT_ACCESS_ERROR", message);
        }
        let command = QiCutEditCommand::MoveTrack {
            sequence_id: input.sequence_id,
            track_id: input.track_id,
            destination_index: input.destination_index,
        };
        let store = self.store.clone();
        match tokio::task::spawn_blocking(move || {
            store.apply(&input.operation_id, input.expected_revision, command)
        })
        .await
        {
            Ok(Ok(result)) => Self::response_ok(result),
            Ok(Err(error)) => Self::response_error(error.code(), error.to_string()),
            Err(error) => Self::response_error("INTERNAL", error.to_string()),
        }
    }

    #[tool(
        name = "caption.set",
        description = "Add or replace one timed caption cue on a captions track. Times are integer microseconds; cue IDs are globally unique within the project."
    )]
    async fn caption_set(
        &self,
        Parameters(input): Parameters<QiCutCaptionSetInput>,
    ) -> Json<QiCutToolResponse> {
        if let Err(message) = self.project_for(&input.project_id) {
            return Self::response_error("PROJECT_ACCESS_ERROR", message);
        }
        let command = QiCutEditCommand::SetCaptionCue {
            sequence_id: input.sequence_id,
            track_id: input.track_id,
            cue: input.cue,
        };
        let store = self.store.clone();
        match tokio::task::spawn_blocking(move || {
            store.apply(&input.operation_id, input.expected_revision, command)
        })
        .await
        {
            Ok(Ok(result)) => Self::response_ok(result),
            Ok(Err(error)) => Self::response_error(error.code(), error.to_string()),
            Err(error) => Self::response_error("INTERNAL", error.to_string()),
        }
    }

    #[tool(
        name = "caption.set_styles",
        description = "Replace the WebVTT STYLE blocks for one captions track without changing its cues or other metadata. Provide raw CSS contents, not STYLE wrappers. Changes use the shared revision-checked undo history; static ::cue rules and inline-timestamp :past/:future states map through the native ASS renderer."
    )]
    async fn caption_set_styles(
        &self,
        Parameters(input): Parameters<QiCutCaptionStylesSetInput>,
    ) -> Json<QiCutToolResponse> {
        if let Err(message) = self.project_for(&input.project_id) {
            return Self::response_error("PROJECT_ACCESS_ERROR", message);
        }
        let total_bytes = input
            .styles
            .iter()
            .fold(0_usize, |total, style| total.saturating_add(style.len()));
        if input.styles.len() > 256
            || total_bytes > 1_048_576
            || input.styles.iter().any(|style| style.len() > 65_536)
        {
            return Self::response_error(
                "INVALID_CAPTION_STYLES",
                "caption styles must contain at most 256 blocks, 64 KiB per block, and 1 MiB total",
            );
        }
        let command = QiCutEditCommand::SetCaptionStyles {
            sequence_id: input.sequence_id,
            track_id: input.track_id,
            styles: input.styles,
        };
        let store = self.store.clone();
        match tokio::task::spawn_blocking(move || {
            store.apply(&input.operation_id, input.expected_revision, command)
        })
        .await
        {
            Ok(Ok(result)) => Self::response_ok(result),
            Ok(Err(error)) => Self::response_error(error.code(), error.to_string()),
            Err(error) => Self::response_error("INTERNAL", error.to_string()),
        }
    }

    #[tool(
        name = "caption.delete",
        description = "Delete one caption cue from a captions track using its globally unique cue ID."
    )]
    async fn caption_delete(
        &self,
        Parameters(input): Parameters<QiCutCaptionDeleteInput>,
    ) -> Json<QiCutToolResponse> {
        if let Err(message) = self.project_for(&input.project_id) {
            return Self::response_error("PROJECT_ACCESS_ERROR", message);
        }
        let command = QiCutEditCommand::DeleteCaptionCue {
            sequence_id: input.sequence_id,
            track_id: input.track_id,
            caption_id: input.caption_id,
        };
        let store = self.store.clone();
        match tokio::task::spawn_blocking(move || {
            store.apply(&input.operation_id, input.expected_revision, command)
        })
        .await
        {
            Ok(Ok(result)) => Self::response_ok(result),
            Ok(Err(error)) => Self::response_error(error.code(), error.to_string()),
            Err(error) => Self::response_error("INTERNAL", error.to_string()),
        }
    }

    #[tool(
        name = "caption.import_vtt",
        description = "Parse WebVTT cue timings and replace all cues on the specified captions track. Provide WebVTT text, up to 1 MiB, instead of a filesystem path."
    )]
    async fn caption_import_vtt(
        &self,
        Parameters(input): Parameters<QiCutCaptionImportInput>,
    ) -> Json<QiCutToolResponse> {
        if let Err(message) = self.project_for(&input.project_id) {
            return Self::response_error("PROJECT_ACCESS_ERROR", message);
        }
        let mut document = match qicut_parse_webvtt_document(&input.webvtt) {
            Ok(document) => document,
            Err(message) => return Self::response_error("INVALID_WEBVTT", message),
        };
        for (index, cue) in document.cues.iter_mut().enumerate() {
            cue.id = qicut_caption_cue_id(&input.track_id, index + 1);
        }
        let cue_count = document.cues.len();
        let command = QiCutEditCommand::ReplaceTrackCaptions {
            sequence_id: input.sequence_id,
            track_id: input.track_id,
            captions: document.cues,
            caption_header: document.header,
            caption_language: input.language,
            caption_label: input.label,
            caption_notes: document.notes,
            caption_regions: document.regions,
            caption_styles: document.styles,
        };
        let store = self.store.clone();
        match tokio::task::spawn_blocking(move || {
            store.apply(&input.operation_id, input.expected_revision, command)
        })
        .await
        {
            Ok(Ok(result)) => Self::response_ok(json!({
                "mutation": result,
                "cue_count": cue_count
            })),
            Ok(Err(error)) => Self::response_error(error.code(), error.to_string()),
            Err(error) => Self::response_error("INTERNAL", error.to_string()),
        }
    }

    #[tool(
        name = "caption.export_vtt",
        description = "Export a captions track as deterministic WebVTT text for review or delivery."
    )]
    fn caption_export_vtt(
        &self,
        Parameters(input): Parameters<QiCutCaptionExportInput>,
    ) -> Json<QiCutToolResponse> {
        let project = match self.project_for(&input.project_id) {
            Ok(project) => project,
            Err(message) => return Self::response_error("PROJECT_ACCESS_ERROR", message),
        };
        let track = project
            .sequences
            .iter()
            .find(|sequence| sequence.id == input.sequence_id)
            .and_then(|sequence| {
                sequence
                    .tracks
                    .iter()
                    .find(|track| track.id == input.track_id)
            });
        let Some(track) = track else {
            return Self::response_error("NOT_FOUND", "sequence or track was not found");
        };
        if track.kind != QiCutTrackKind::Captions {
            return Self::response_error(
                "INVALID_OPERATION",
                "the selected track is not a captions track",
            );
        }
        Self::response_ok(json!({
            "cue_count": track.captions.len(),
            "language": track.caption_language,
            "label": track.caption_label,
            "webvtt": qicut_format_webvtt_document(&QiCutWebVttDocument {
                header: track.caption_header.clone(),
                notes: track.caption_notes.clone(),
                regions: track.caption_regions.clone(),
                styles: track.caption_styles.clone(),
                cues: track.captions.clone(),
            })
        }))
    }

    #[tool(
        name = "composition.create",
        description = "Create a native animation composition with explicit dimensions and duration. Uses integer microseconds and a project revision precondition."
    )]
    async fn composition_create(
        &self,
        Parameters(input): Parameters<QiCutCompositionCreateInput>,
    ) -> Json<QiCutToolResponse> {
        if let Err(message) = self.project_for(&input.project_id) {
            return Self::response_error("PROJECT_ACCESS_ERROR", message);
        }
        let composition = QiCutComposition {
            id: input.composition_id,
            name: input.name,
            width: input.width,
            height: input.height,
            duration_us: input.duration_us,
            layers: Vec::new(),
        };
        let command = QiCutEditCommand::CreateComposition { composition };
        let store = self.store.clone();
        match tokio::task::spawn_blocking(move || {
            store.apply(&input.operation_id, input.expected_revision, command)
        })
        .await
        {
            Ok(Ok(result)) => Self::response_ok(result),
            Ok(Err(error)) => Self::response_error(error.code(), error.to_string()),
            Err(error) => Self::response_error("INTERNAL", error.to_string()),
        }
    }

    #[tool(
        name = "composition.delete",
        description = "Delete an unreferenced native composition. QiCut rejects the operation while a timeline clip or nested composition layer references it, so successful removal cannot leave dangling IDs."
    )]
    async fn composition_delete(
        &self,
        Parameters(input): Parameters<QiCutCompositionDeleteInput>,
    ) -> Json<QiCutToolResponse> {
        if let Err(message) = self.project_for(&input.project_id) {
            return Self::response_error("PROJECT_ACCESS_ERROR", message);
        }
        let command = QiCutEditCommand::DeleteComposition {
            composition_id: input.composition_id,
        };
        let store = self.store.clone();
        match tokio::task::spawn_blocking(move || {
            store.apply(&input.operation_id, input.expected_revision, command)
        })
        .await
        {
            Ok(Ok(result)) => Self::response_ok(result),
            Ok(Err(error)) => Self::response_error(error.code(), error.to_string()),
            Err(error) => Self::response_error("INTERNAL", error.to_string()),
        }
    }

    #[tool(
        name = "layer.add",
        description = "Add a typed native text, shape, asset, or nested-composition layer to an existing composition."
    )]
    async fn layer_add(
        &self,
        Parameters(input): Parameters<QiCutLayerAddInput>,
    ) -> Json<QiCutToolResponse> {
        if let Err(message) = self.project_for(&input.project_id) {
            return Self::response_error("PROJECT_ACCESS_ERROR", message);
        }
        let command = QiCutEditCommand::AddLayer {
            composition_id: input.composition_id,
            layer: input.layer,
        };
        let store = self.store.clone();
        match tokio::task::spawn_blocking(move || {
            store.apply(&input.operation_id, input.expected_revision, command)
        })
        .await
        {
            Ok(Ok(result)) => Self::response_ok(result),
            Ok(Err(error)) => Self::response_error(error.code(), error.to_string()),
            Err(error) => Self::response_error("INTERNAL", error.to_string()),
        }
    }

    #[tool(
        name = "layer.delete",
        description = "Delete one native layer from a composition by composition_id and layer_id. Removes its content, visual settings, and keyframes in one undoable project mutation."
    )]
    async fn layer_delete(
        &self,
        Parameters(input): Parameters<QiCutLayerDeleteInput>,
    ) -> Json<QiCutToolResponse> {
        if let Err(message) = self.project_for(&input.project_id) {
            return Self::response_error("PROJECT_ACCESS_ERROR", message);
        }
        let command = QiCutEditCommand::DeleteLayer {
            composition_id: input.composition_id,
            layer_id: input.layer_id,
        };
        let store = self.store.clone();
        match tokio::task::spawn_blocking(move || {
            store.apply(&input.operation_id, input.expected_revision, command)
        })
        .await
        {
            Ok(Ok(result)) => Self::response_ok(result),
            Ok(Err(error)) => Self::response_error(error.code(), error.to_string()),
            Err(error) => Self::response_error("INTERNAL", error.to_string()),
        }
    }

    #[tool(
        name = "layer.set_visual",
        description = "Set a composition layer's position, dimensions, rotation, center-relative 2D anchor offset, opacity, rectangular crop inset, object-fit mode, and OpenFilm CSS blend_mode. Anchor x_offset_px/y_offset_px are pixel offsets from the fitted box center. Crop percentages are top/right/bottom/left of the fitted layer box. Use layer.set_crop or layer.set_anchor to update one field without replacing other visual settings. Uses a project revision precondition."
    )]
    async fn layer_set_visual(
        &self,
        Parameters(input): Parameters<QiCutLayerVisualInput>,
    ) -> Json<QiCutToolResponse> {
        if let Err(message) = self.project_for(&input.project_id) {
            return Self::response_error("PROJECT_ACCESS_ERROR", message);
        }
        let command = QiCutEditCommand::SetLayerVisual {
            layer_id: input.layer_id,
            visual: input.visual,
        };
        let store = self.store.clone();
        match tokio::task::spawn_blocking(move || {
            store.apply(&input.operation_id, input.expected_revision, command)
        })
        .await
        {
            Ok(Ok(result)) => Self::response_ok(result),
            Ok(Err(error)) => Self::response_error(error.code(), error.to_string()),
            Err(error) => Self::response_error("INTERNAL", error.to_string()),
        }
    }

    #[tool(
        name = "layer.set_crop",
        description = "Set or reset only a composition layer's rectangular inset crop without changing its transform, opacity, object-fit, or blend mode. Percentages are relative to the fitted layer box in top/right/bottom/left order; each edge accepts -100..100 and zero on all edges removes the crop. The same crop is applied in composition preview and export."
    )]
    async fn layer_set_crop(
        &self,
        Parameters(input): Parameters<QiCutLayerCropInput>,
    ) -> Json<QiCutToolResponse> {
        if let Err(message) = self.project_for(&input.project_id) {
            return Self::response_error("PROJECT_ACCESS_ERROR", message);
        }
        let command = QiCutEditCommand::SetLayerCrop {
            layer_id: input.layer_id,
            crop: input.crop,
        };
        let store = self.store.clone();
        match tokio::task::spawn_blocking(move || {
            store.apply(&input.operation_id, input.expected_revision, command)
        })
        .await
        {
            Ok(Ok(result)) => Self::response_ok(result),
            Ok(Err(error)) => Self::response_error(error.code(), error.to_string()),
            Err(error) => Self::response_error("INTERNAL", error.to_string()),
        }
    }

    #[tool(
        name = "layer.set_anchor",
        description = "Set only a composition layer's 2D transform anchor offset from the fitted box center. x_offset_px and y_offset_px are stage-pixel offsets; the shared composition renderer applies the anchor to static rotation and keyed scale/rotation. Use zero offsets for the box center."
    )]
    async fn layer_set_anchor(
        &self,
        Parameters(input): Parameters<QiCutLayerAnchorInput>,
    ) -> Json<QiCutToolResponse> {
        if let Err(message) = self.project_for(&input.project_id) {
            return Self::response_error("PROJECT_ACCESS_ERROR", message);
        }
        let command = QiCutEditCommand::SetLayerAnchor {
            layer_id: input.layer_id,
            anchor: input.anchor,
        };
        let store = self.store.clone();
        match tokio::task::spawn_blocking(move || {
            store.apply(&input.operation_id, input.expected_revision, command)
        })
        .await
        {
            Ok(Ok(result)) => Self::response_ok(result),
            Ok(Err(error)) => Self::response_error(error.code(), error.to_string()),
            Err(error) => Self::response_error("INTERNAL", error.to_string()),
        }
    }

    #[tool(
        name = "layer.set_blend_mode",
        description = "Set one native composition layer's OpenFilm CSS blend mode without changing its other visual properties. All 17 modes, including hue, saturation, color, and luminosity, render in the shared preview/export graph."
    )]
    async fn layer_set_blend_mode(
        &self,
        Parameters(input): Parameters<QiCutLayerBlendModeInput>,
    ) -> Json<QiCutToolResponse> {
        let project = match self.project_for(&input.project_id) {
            Ok(project) => project,
            Err(message) => return Self::response_error("PROJECT_ACCESS_ERROR", message),
        };
        let Some(layer) = project
            .compositions
            .iter()
            .flat_map(|composition| &composition.layers)
            .find(|layer| layer.id == input.layer_id)
        else {
            return Self::response_error("NOT_FOUND", "layer_id was not found");
        };
        let mut visual = layer.visual.clone();
        visual.blend_mode = input.blend_mode;
        let command = QiCutEditCommand::SetLayerVisual {
            layer_id: input.layer_id,
            visual,
        };
        let store = self.store.clone();
        match tokio::task::spawn_blocking(move || {
            store.apply(&input.operation_id, input.expected_revision, command)
        })
        .await
        {
            Ok(Ok(result)) => Self::response_ok(result),
            Ok(Err(error)) => Self::response_error(error.code(), error.to_string()),
            Err(error) => Self::response_error("INTERNAL", error.to_string()),
        }
    }

    #[tool(
        name = "layer.set_content",
        description = "Replace the typed content of a native composition layer: text, rectangle/ellipse/line, registered asset, or nested composition. Project validation checks the new content and referenced IDs before committing the undoable change."
    )]
    async fn layer_set_content(
        &self,
        Parameters(input): Parameters<QiCutLayerContentInput>,
    ) -> Json<QiCutToolResponse> {
        if let Err(message) = self.project_for(&input.project_id) {
            return Self::response_error("PROJECT_ACCESS_ERROR", message);
        }
        let command = QiCutEditCommand::SetLayerContent {
            layer_id: input.layer_id,
            content: input.content,
        };
        let store = self.store.clone();
        match tokio::task::spawn_blocking(move || {
            store.apply(&input.operation_id, input.expected_revision, command)
        })
        .await
        {
            Ok(Ok(result)) => Self::response_ok(result),
            Ok(Err(error)) => Self::response_error(error.code(), error.to_string()),
            Err(error) => Self::response_error("INTERNAL", error.to_string()),
        }
    }

    #[tool(
        name = "animation.set_keyframes",
        description = "Replace the ordered keyframe list for one typed property on one composition layer. Keyframes use integer microseconds and typed values; position, scale, and anchor are vector2 values; rotation_deg, opacity, filter_brightness (0..4), filter_contrast (0..4), filter_saturation (0..3), filter_hue_deg (-36000..36000), filter_grayscale (0..1), filter_invert (0..1), filter_blur_px (0..64 px), and filter_glow_px (0..64 px) are scalar values; text is a string. Blur and glow are sampled at the render frame rate. Anchor is an x,y pixel offset from the fitted box center. Unsupported expressions are rejected."
    )]
    async fn animation_set_keyframes(
        &self,
        Parameters(input): Parameters<QiCutKeyframesSetInput>,
    ) -> Json<QiCutToolResponse> {
        if let Err(message) = self.project_for(&input.project_id) {
            return Self::response_error("PROJECT_ACCESS_ERROR", message);
        }
        let command = QiCutEditCommand::SetKeyframes {
            composition_id: input.composition_id,
            layer_id: input.layer_id,
            property: input.property,
            keyframes: input.keyframes,
        };
        let store = self.store.clone();
        match tokio::task::spawn_blocking(move || {
            store.apply(&input.operation_id, input.expected_revision, command)
        })
        .await
        {
            Ok(Ok(result)) => Self::response_ok(result),
            Ok(Err(error)) => Self::response_error(error.code(), error.to_string()),
            Err(error) => Self::response_error("INTERNAL", error.to_string()),
        }
    }

    #[tool(
        name = "animation.set_text_split",
        description = "Set an OpenFilm-style split animation on one native text layer. Presets are fade, rise, pop, blur, typewriter, and drop; duration_us is optional and defaults to the OpenFilm preset duration. Split by character, whitespace-delimited word, or line; choose forward, reverse, center, or deterministic count-seeded random order; and in/out direction. Whitespace stays in its original layout. start_us is required; optional stagger_us defaults to 40 ms (60 ms for typewriter), and optional duration_us defaults to the selected preset duration. All times use composition-local integer microseconds; pass stagger_us: 0 for simultaneous units. At most 2048 units and 60 seconds per unit are accepted. Preview and export share the same schedule. Use animation.clear_text_split to remove it."
    )]
    async fn animation_set_text_split(
        &self,
        Parameters(input): Parameters<QiCutTextAnimationSetInput>,
    ) -> Json<QiCutToolResponse> {
        if let Err(message) = self.project_for(&input.project_id) {
            return Self::response_error("PROJECT_ACCESS_ERROR", message);
        }
        let command = QiCutEditCommand::SetTextAnimation {
            layer_id: input.layer_id,
            animation: Some(input.animation),
        };
        let store = self.store.clone();
        match tokio::task::spawn_blocking(move || {
            store.apply(&input.operation_id, input.expected_revision, command)
        })
        .await
        {
            Ok(Ok(result)) => Self::response_ok(result),
            Ok(Err(error)) => Self::response_error(error.code(), error.to_string()),
            Err(error) => Self::response_error("INTERNAL", error.to_string()),
        }
    }

    #[tool(
        name = "animation.clear_text_split",
        description = "Clear the split reveal configuration from one native text layer through the revision-checked undo journal."
    )]
    async fn animation_clear_text_split(
        &self,
        Parameters(input): Parameters<QiCutTextAnimationClearInput>,
    ) -> Json<QiCutToolResponse> {
        if let Err(message) = self.project_for(&input.project_id) {
            return Self::response_error("PROJECT_ACCESS_ERROR", message);
        }
        let command = QiCutEditCommand::SetTextAnimation {
            layer_id: input.layer_id,
            animation: None,
        };
        let store = self.store.clone();
        match tokio::task::spawn_blocking(move || {
            store.apply(&input.operation_id, input.expected_revision, command)
        })
        .await
        {
            Ok(Ok(result)) => Self::response_ok(result),
            Ok(Err(error)) => Self::response_error(error.code(), error.to_string()),
            Err(error) => Self::response_error("INTERNAL", error.to_string()),
        }
    }
}

#[tool_handler(
    name = "QiCut",
    version = "0.1.0",
    instructions = "QiCut is a native video editing and animation project. Read capabilities and project state before editing. Use revision-checked tools for all changes. Frame preview and export use the same render graph; clips and composition layers support transform, opacity, and CSS filter keyframes."
)]
impl ServerHandler for QiCutMcpServer {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(
            ServerCapabilities::builder()
                .enable_tools()
                .enable_resources()
                .build(),
        )
        .with_server_info(Implementation::new("QiCut", env!("CARGO_PKG_VERSION")))
        .with_instructions(
            "QiCut is a native video editing and animation project. Read capabilities and project state before editing. Use revision-checked tools for all changes. Frame preview and export use the same render graph; clips and composition layers support transform, opacity, and CSS filter keyframes where listed in engine.capabilities."
                .to_owned(),
        )
    }

    async fn list_resources(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListResourcesResult, McpError> {
        let store = self.store.clone();
        let project = tokio::task::spawn_blocking(move || store.snapshot())
            .await
            .map_err(|error| McpError::internal_error(error.to_string(), None))?
            .map_err(|error| McpError::internal_error(error.to_string(), None))?;
        if project.project_id != self.project_id {
            return Err(McpError::resource_not_found(
                "configured QiCut project no longer matches its manifest",
                None,
            ));
        }
        let base = format!("qicut://projects/{}/", self.project_id);
        let mut resources = vec![
            Resource::new("qicut://guides/system-prompt", "QiCut AI system prompt")
                .with_description("MCP-first editing instructions and capability-safe collaboration rules.")
                .with_mime_type("text/markdown"),
            Resource::new("qicut://skills/index", "QiCut AI skill index")
                .with_description("Task-specific editing, animation, review, and media/render workflows.")
                .with_mime_type("text/markdown"),
            Resource::new(format!("{base}summary"), "QiCut project summary")
                .with_description("Project identity, revision, asset inventory, and sequence/composition overview.")
                .with_mime_type("application/json"),
            Resource::new(format!("{base}desktop-context"), "QiCut desktop selection context")
                .with_description("Read-only live native desktop workspace, playhead, and current edit selection; available only while the desktop context heartbeat is fresh.")
                .with_mime_type("application/json"),
            Resource::new(format!("{base}review"), "QiCut review annotations")
                .with_description("Project review notes and frame regions, including resolved state.")
                .with_mime_type("application/json"),
        ];
        resources.extend(qicut_guides::QICUT_SKILLS.iter().map(|(name, _)| {
            Resource::new(
                format!("qicut://skills/{name}"),
                format!("QiCut skill: {name}"),
            )
            .with_description("A capability-bounded QiCut MCP workflow guide.")
            .with_mime_type("text/markdown")
        }));
        resources.extend(project.sequences.iter().map(|sequence| {
            Resource::new(
                format!("{base}sequences/{}/timeline", sequence.id),
                format!("QiCut timeline: {}", sequence.name),
            )
            .with_description(
                "Sequence settings, tracks, media clips, captions, and animation data.",
            )
            .with_mime_type("application/json")
        }));
        resources.extend(project.compositions.iter().map(|composition| {
            Resource::new(
                format!("{base}compositions/{}", composition.id),
                format!("QiCut composition: {}", composition.name),
            )
            .with_description(
                "Native composition layers, typed content, transforms, and keyframes.",
            )
            .with_mime_type("application/json")
        }));
        resources.extend(project.canvases.iter().map(|board| {
            Resource::new(
                format!("{base}canvases/{}", board.id),
                format!("QiCut Canvas: {}", board.name),
            )
            .with_description("Typed notes, media references, groups, generation briefs, and ordered graph connections.")
            .with_mime_type("application/json")
        }));
        Ok(ListResourcesResult::with_all_items(resources))
    }

    async fn list_resource_templates(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListResourceTemplatesResult, McpError> {
        Ok(ListResourceTemplatesResult::with_all_items(vec![
            ResourceTemplate::new("qicut://skills/{name}", "QiCut task skill")
                .with_description(
                    "Read one built-in QiCut editing, animation, review, or media/render skill.",
                )
                .with_mime_type("text/markdown"),
            ResourceTemplate::new("qicut://jobs/{job_id}", "QiCut render job")
                .with_description(
                    "Durable live, terminal, or interrupted render job state for this QiCut project; after restart, use render.resume to rerun from the pinned snapshot.",
                )
                .with_mime_type("application/json"),
        ]))
    }

    async fn read_resource(
        &self,
        request: ReadResourceRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<ReadResourceResponse, McpError> {
        let uri = request.uri;
        if uri == "qicut://guides/system-prompt" {
            return Ok(ReadResourceResult::new(vec![ResourceContents::text(
                qicut_guides::QICUT_SYSTEM_PROMPT,
                uri,
            )])
            .into());
        }
        if uri == "qicut://skills/index" {
            return Ok(ReadResourceResult::new(vec![ResourceContents::text(
                qicut_guides::QICUT_SKILL_INDEX,
                uri,
            )])
            .into());
        }
        if let Some(skill_name) = uri.strip_prefix("qicut://skills/") {
            if !skill_name.is_empty()
                && !skill_name.contains('/')
                && let Some(skill) = qicut_guides::qicut_skill(skill_name)
            {
                return Ok(
                    ReadResourceResult::new(vec![ResourceContents::text(skill, uri)]).into(),
                );
            }
            return Err(McpError::resource_not_found(uri, None));
        }
        if let Some(job_id) = uri.strip_prefix("qicut://jobs/") {
            if !job_id.is_empty()
                && !job_id.contains('/')
                && let Ok(job) = self.render_jobs.get(&self.project_id, job_id)
            {
                let text = qicut_resource_json(&job)?;
                return Ok(ReadResourceResult::new(vec![ResourceContents::text(text, uri)]).into());
            }
            return Err(McpError::resource_not_found(uri, None));
        }

        let base = format!("qicut://projects/{}/", self.project_id);
        if !uri.starts_with(&base) {
            return Err(McpError::resource_not_found(uri, None));
        }
        let store = self.store.clone();
        let project = tokio::task::spawn_blocking(move || store.snapshot())
            .await
            .map_err(|error| McpError::internal_error(error.to_string(), None))?
            .map_err(|error| McpError::internal_error(error.to_string(), None))?;
        if project.project_id != self.project_id {
            return Err(McpError::resource_not_found(uri, None));
        }
        let summary_uri = format!("{base}summary");
        let desktop_context_uri = format!("{base}desktop-context");
        let review_uri = format!("{base}review");
        let value = if uri == desktop_context_uri {
            Some(
                self.desktop_context_snapshot(&self.project_id)
                    .map_err(|(code, message)| {
                        McpError::internal_error(format!("{code}: {message}"), None)
                    })?,
            )
        } else if uri == summary_uri {
            Some(json!({
                "product": QICUT_PRODUCT_MARKER,
                "project_id": project.project_id,
                "name": project.name,
                "revision": project.revision,
                "schema_version": project.schema_version,
                "asset_count": project.assets.len(),
                "assets": &project.assets,
                "lut_count": project.luts.len(),
                "luts": &project.luts,
                "sequences": project.sequences.iter().map(|sequence| json!({
                    "id": sequence.id,
                    "name": sequence.name,
                    "width": sequence.width,
                    "height": sequence.height,
                    "frame_rate": sequence.frame_rate,
                    "track_count": sequence.tracks.len(),
                })).collect::<Vec<_>>(),
                "composition_count": project.compositions.len(),
                "canvas_count": project.canvases.len(),
            }))
        } else if uri == review_uri {
            Some(json!({
                "project_id": project.project_id,
                "revision": project.revision,
                "annotations": project.review_annotations,
            }))
        } else if let Some(suffix) = uri.strip_prefix(&format!("{base}sequences/")) {
            suffix.split_once('/').and_then(|(sequence_id, resource_kind)| {
                (resource_kind == "timeline")
                    .then(|| {
                        project
                            .sequences
                            .iter()
                            .find(|sequence| sequence.id == sequence_id)
                    })
                    .flatten()
                    .map(|sequence| json!({ "project_id": project.project_id, "revision": project.revision, "sequence": sequence }))
            })
        } else if let Some(composition_id) = uri.strip_prefix(&format!("{base}compositions/")) {
            if composition_id.contains('/') {
                None
            } else {
                project
                    .compositions
                    .iter()
                    .find(|composition| composition.id == composition_id)
                    .map(|composition| json!({ "project_id": project.project_id, "revision": project.revision, "composition": composition }))
            }
        } else if let Some(board_id) = uri.strip_prefix(&format!("{base}canvases/")) {
            if board_id.contains('/') {
                None
            } else {
                project
                    .canvases
                    .iter()
                    .find(|board| board.id == board_id)
                    .map(|board| json!({ "project_id": project.project_id, "revision": project.revision, "board": board }))
            }
        } else {
            None
        };
        let Some(value) = value else {
            return Err(McpError::resource_not_found(uri, None));
        };
        let text = qicut_resource_json(&value)?;
        Ok(ReadResourceResult::new(vec![ResourceContents::text(text, uri)]).into())
    }
}

fn qicut_resource_json(value: &impl Serialize) -> Result<String, McpError> {
    serde_json::to_string_pretty(value)
        .map_err(|error| McpError::internal_error(error.to_string(), None))
}

pub async fn run_qicut_mcp(store: QiCutProjectStore, project: &QiCutProject) -> anyhow::Result<()> {
    let service = QiCutMcpServer::new(store, project)
        .map_err(anyhow::Error::msg)?
        .serve(stdio())
        .await?;
    service.waiting().await?;
    Ok(())
}

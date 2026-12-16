#![recursion_limit = "512"]

//! QiCut command line for environment diagnosis and project inspection.

use std::{
    collections::{BTreeMap, BTreeSet},
    env,
    future::Future,
    io::{Read, Write},
    path::{Path, PathBuf},
    pin::Pin,
    process::{Command, ExitCode},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use anyhow::Context;
use clap::{Parser, Subcommand, ValueEnum};
use image::{DynamicImage, ImageFormat, Rgba, RgbaImage, imageops::FilterType};
use qicut_core::{
    QiCutEditCommand, QiCutMediaImportRequest, QiCutProjectStore, QiCutTrackCaptionBatch,
    QiCutTrackTransitionBatch,
};
use qicut_media::{
    QiCutMediaProbe, qicut_analyze_media_import, qicut_builtin_sound, qicut_openfilm_library_item,
    qicut_search_builtin_sounds, qicut_search_local_media, qicut_search_openfilm_library,
};
use qicut_openfilm::QiCutOpenFilmImporter;
use qicut_project::{
    QiCutAssetDimensions, QiCutAssetKind, QiCutAssetProvenance, QiCutProject, QiCutSequence,
    QiCutTrackKind, QiCutWebVttDocument, qicut_build_canvas_template,
    qicut_canvas_template_catalog, qicut_format_webvtt_document,
};
use qicut_render::{
    QiCutAudioExportOptions, QiCutAudioStemExportOptions, QiCutAudioStemGrouping, QiCutFrameFill,
    QiCutGifExportOptions, QiCutRenderEngine, QiCutRenderOptions, QiCutRenderQuality,
    QiCutRenderVideoCodec, QiCutStillBatchExportOptions, QiCutStillExportOptions, QiCutStillFormat,
    QiCutStillSetDelivery, qicut_render_openfilm_animated_sticker,
};
use qicut_services::{
    QiCutMcpStdioServerInput, QiCutMcpStdioStore, QiCutServiceConfigInput, QiCutServiceStore,
    qicut_fetch_openfilm_library_file,
};
use rmcp::ServiceExt;
use serde::Serialize;
use serde_json::json;
use zeroize::Zeroizing;

#[path = "QiCutGuides.rs"]
mod qicut_guides;
#[path = "QiCutMCP.rs"]
mod qicut_mcp;

#[derive(Debug, Parser)]
#[command(name = "qicut", version, about = "QiCut project and media tools")]
struct QiCutCli {
    #[command(subcommand)]
    command: QiCutCliCommand,
}

#[derive(Clone, Copy, Debug, Default, ValueEnum)]
enum QiCutCliFrameFill {
    #[default]
    Contain,
    Cover,
}

#[derive(Clone, Copy, Debug, ValueEnum)]
enum QiCutCliRenderQuality {
    Standard,
    High,
    Master,
}

impl From<QiCutCliRenderQuality> for QiCutRenderQuality {
    fn from(quality: QiCutCliRenderQuality) -> Self {
        match quality {
            QiCutCliRenderQuality::Standard => Self::Standard,
            QiCutCliRenderQuality::High => Self::High,
            QiCutCliRenderQuality::Master => Self::Master,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, ValueEnum)]
enum QiCutCliRenderVideoCodec {
    #[default]
    H264,
    H265,
    Vp9,
    Png,
    #[value(name = "prores422hq")]
    Prores422Hq,
    #[value(name = "prores4444")]
    Prores4444,
}

impl From<QiCutCliRenderVideoCodec> for QiCutRenderVideoCodec {
    fn from(codec: QiCutCliRenderVideoCodec) -> Self {
        match codec {
            QiCutCliRenderVideoCodec::H264 => Self::H264,
            QiCutCliRenderVideoCodec::H265 => Self::H265,
            QiCutCliRenderVideoCodec::Vp9 => Self::Vp9,
            QiCutCliRenderVideoCodec::Png => Self::Png,
            QiCutCliRenderVideoCodec::Prores422Hq => Self::Prores422Hq,
            QiCutCliRenderVideoCodec::Prores4444 => Self::Prores4444,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, ValueEnum)]
enum QiCutCliStillFormat {
    #[default]
    Png,
    Jpg,
}

#[derive(Clone, Copy, Debug, Default, ValueEnum)]
enum QiCutCliStillSetDelivery {
    #[default]
    Zip,
    Files,
    Pdf,
    Pptx,
}

#[derive(Debug, Subcommand)]
enum QiCutCliCommand {
    /// Report the QiCut, FFmpeg, and FFprobe runtime available on this machine.
    Doctor,
    /// Print QiCut's MCP-first system prompt for an AI agent.
    Prompt,
    /// List the task-specific QiCut AI skills.
    Skills,
    /// Print one built-in AI skill: editing, animation, review, color, or media-render.
    Skill { name: String },
    /// Manage the current user's Agent Skills shared across projects.
    GlobalSkills {
        #[command(subcommand)]
        command: QiCutGlobalSkillsCliCommand,
    },
    /// Search or import media through QiCut's offline media workflow.
    Get {
        #[command(subcommand)]
        command: QiCutGetCommand,
    },
    /// Search or fetch public web information using configured services.
    Web {
        #[command(subcommand)]
        command: QiCutWebCommand,
    },
    /// Generate a project image or speech through a configured provider.
    Generate {
        #[command(subcommand)]
        command: QiCutGenerateCommand,
    },
    /// Inspect or retrieve an existing asynchronous video generation.
    VideoJobs {
        #[command(subcommand)]
        command: QiCutVideoJobsCommand,
    },
    /// Submit, inspect, or retrieve Fal image jobs.
    ImageJobs {
        #[command(subcommand)]
        command: QiCutImageJobsCommand,
    },
    /// Transcribe an existing project audio or video asset.
    Transcribe {
        #[arg(long)]
        project: PathBuf,
        #[arg(long)]
        service_id: String,
        #[arg(long)]
        asset_id: String,
        #[arg(long)]
        model: String,
        #[arg(long)]
        provider: Option<String>,
        #[arg(long)]
        language: Option<String>,
        #[arg(long)]
        prompt: Option<String>,
    },
    /// Import an SRT or WebVTT file into an existing captions track.
    ImportSubtitles {
        #[arg(long, default_value = "QiCut.project.json")]
        project: PathBuf,
        #[arg(long)]
        sequence_id: String,
        #[arg(long)]
        track_id: String,
        #[arg(long)]
        file: PathBuf,
        #[arg(long)]
        language: Option<String>,
        #[arg(long)]
        label: Option<String>,
        #[arg(long)]
        operation_id: Option<String>,
    },
    /// Export a captions track as WebVTT under project exports.
    ExportSubtitles {
        #[arg(long, default_value = "QiCut.project.json")]
        project: PathBuf,
        #[arg(long)]
        sequence_id: String,
        #[arg(long)]
        track_id: String,
        #[arg(long)]
        output_name: String,
    },
    /// Configure or inspect user-owned HTTP services used by the MCP service tools.
    Service {
        #[command(subcommand)]
        command: QiCutServiceCliCommand,
    },
    /// Configure native local MCP servers trusted by this Windows user.
    Mcp {
        #[command(subcommand)]
        command: QiCutCliMcpCommand,
    },
    /// Discover and install bundled native workbenches.
    Plugin {
        #[command(subcommand)]
        command: QiCutPluginCliCommand,
    },
    /// List and apply built-in, editable Canvas templates.
    Canvas {
        #[command(subcommand)]
        command: QiCutCanvasCliCommand,
    },
    /// Open a QiCut project in the native desktop editor without starting a browser.
    Open {
        /// A QiCut.project.json file or its containing project directory.
        #[arg(value_name = "PROJECT", default_value = ".")]
        project: PathBuf,
    },
    /// Print a parseable project manifest and its semantic diagnostics as JSON.
    Inspect {
        #[arg(long, default_value = "QiCut.project.json")]
        project: PathBuf,
    },
    /// Validate a project manifest and return a nonzero status when it is invalid.
    Validate {
        #[arg(long, default_value = "QiCut.project.json")]
        project: PathBuf,
    },
    /// Export a portable, checksummed QiCut project package with all registered media and LUTs.
    PackageExport {
        #[arg(long, default_value = "QiCut.project.json")]
        project: PathBuf,
        /// Output path for a new `.qicutpkg` file; existing files are never overwritten.
        #[arg(long)]
        package: PathBuf,
    },
    /// Verify and import a `.qicutpkg` file into a new project directory.
    PackageImport {
        #[arg(long)]
        package: PathBuf,
        /// New directory to create for the imported QiCut project.
        #[arg(long)]
        destination: PathBuf,
    },
    /// Measure sequence audio loudness without changing the project.
    AnalyzeAudio {
        #[arg(long, default_value = "QiCut.project.json")]
        project: PathBuf,
        #[arg(long)]
        sequence_id: String,
        /// Inclusive timeline range start in microseconds; requires --to-us.
        #[arg(long)]
        from_us: Option<u64>,
        /// Exclusive timeline range end in microseconds; requires --from-us.
        #[arg(long)]
        to_us: Option<u64>,
    },
    /// Render one deterministic frame from a sequence to project exports.
    Preview {
        #[arg(long, default_value = "QiCut.project.json")]
        project: PathBuf,
        #[arg(long)]
        sequence_id: String,
        #[arg(long)]
        time_us: u64,
        #[arg(long, default_value = "QiCut-preview.png")]
        output_name: String,
        #[arg(long)]
        overwrite: bool,
    },
    /// Inspect a sequence as a timestamped contact sheet rendered by the project preview engine.
    Look {
        #[arg(long, default_value = "QiCut.project.json")]
        project: PathBuf,
        /// Defaults to the first project sequence.
        #[arg(long)]
        sequence_id: Option<String>,
        /// Add one or more exact sample times in integer microseconds.
        #[arg(long = "time-us")]
        time_us: Vec<u64>,
        /// Optional inclusive start of a sampled range, in microseconds.
        #[arg(long)]
        from_us: Option<u64>,
        /// Optional exclusive end of a sampled range, in microseconds.
        #[arg(long)]
        to_us: Option<u64>,
        /// Number of samples for a range or whole-sequence overview (1-200).
        #[arg(long, default_value_t = 12)]
        count: usize,
        #[arg(long, default_value = "QiCut-look.png")]
        output_name: String,
        #[arg(long)]
        overwrite: bool,
    },
    /// Export a sequence to MP4, or to alpha-capable MOV when --alpha is set.
    Render {
        #[arg(long, default_value = "QiCut.project.json")]
        project: PathBuf,
        #[arg(long)]
        sequence_id: String,
        /// Defaults to QiCut-export with the selected codec extension (.mp4, .webm, or .mov).
        #[arg(long)]
        output_name: Option<String>,
        /// Preserve transparency with an alpha-capable codec or PNG frame-sequence ZIP.
        #[arg(long)]
        alpha: bool,
        /// Output 3840 pixels wide while preserving aspect ratio.
        #[arg(long = "4k")]
        four_k: bool,
        /// Scale output by a factor from 0.1 through 8; overrides --4k.
        #[arg(long)]
        scale: Option<f64>,
        /// Inclusive timeline range start in microseconds; requires --to-us.
        #[arg(long)]
        from_us: Option<u64>,
        /// Exclusive timeline range end in microseconds; requires --from-us.
        #[arg(long)]
        to_us: Option<u64>,
        /// Apply temporal supersampling to video output.
        #[arg(long)]
        blur: bool,
        /// Temporal samples per output frame, from 1 through 64; defaults to 8 with --blur.
        #[arg(long)]
        samples: Option<u32>,
        /// Exposure as a fraction of one frame, from 0 through 1; defaults to 0.5.
        #[arg(long)]
        shutter: Option<f64>,
        /// Normalize the mix to an integrated loudness target from -70 through -5 LUFS.
        #[arg(long = "loudness-lufs")]
        loudness_lufs: Option<f64>,
        /// Video codec; H.264 is the default. PNG emits a silent ZIP of numbered frames; other codecs emit MP4/WebM/MOV.
        #[arg(long, value_enum, default_value = "h264")]
        video_codec: QiCutCliRenderVideoCodec,
        /// H.264/H.265/VP9 quality: CRF 23/18/14, 28/23/14, or 36/30/20. ProRes and PNG use fixed encoding.
        #[arg(long, value_enum, conflicts_with = "bitrate")]
        quality: Option<QiCutCliRenderQuality>,
        /// H.264/H.265/VP9 bitrate in bits per second, from 100000 through 200000000.
        #[arg(long, conflicts_with = "quality")]
        bitrate: Option<u64>,
        /// Peak bitrate from bitrate through twice bitrate; requires --bitrate.
        #[arg(long, requires = "bitrate")]
        maxrate: Option<u64>,
        /// Omit the sequence audio track.
        #[arg(long)]
        no_audio: bool,
        #[arg(long)]
        overwrite: bool,
    },
    /// Export one full-quality PNG or JPG still from the timeline.
    ExportStill {
        #[arg(long, default_value = "QiCut.project.json")]
        project: PathBuf,
        #[arg(long)]
        sequence_id: String,
        /// Defaults to QiCut-poster.png.
        #[arg(long)]
        output_name: Option<String>,
        /// Timeline moment in microseconds; defaults to the sequence midpoint.
        #[arg(long)]
        at_us: Option<u64>,
        /// Requested short edge in pixels (64-4096); defaults to the frame's native short edge.
        #[arg(long)]
        short_edge: Option<f64>,
        /// Optional delivery ratio such as 16:9 or 9:16; defaults to native.
        #[arg(long)]
        frame: Option<String>,
        /// Fit with centered bars or crop to fill.
        #[arg(long, value_enum, default_value = "contain")]
        fill: QiCutCliFrameFill,
        #[arg(long)]
        overwrite: bool,
    },
    /// Export frame-aligned stills as a ZIP, numbered files, PDF pages, or PPTX slides.
    ExportStills {
        #[arg(long, default_value = "QiCut.project.json")]
        project: PathBuf,
        #[arg(long)]
        sequence_id: String,
        /// Plain output base name without an extension.
        #[arg(long, default_value = "QiCut-stills")]
        output_name: String,
        /// Explicit timeline moment in microseconds; repeat up to 500 times for ZIP/files or 200 for PDF/PPTX. Omit for scene midpoints.
        #[arg(long = "at-us")]
        at_us: Vec<u64>,
        /// Page format for ZIP/files; PDF/PPTX always use JPEG pages.
        #[arg(long, value_enum, default_value = "png")]
        format: QiCutCliStillFormat,
        #[arg(long, value_enum, default_value = "zip")]
        delivery: QiCutCliStillSetDelivery,
        /// Requested short edge in pixels (64-4096); defaults to the native frame size.
        #[arg(long)]
        short_edge: Option<f64>,
        /// Optional delivery ratio such as 16:9 or 9:16; defaults to native.
        #[arg(long)]
        frame: Option<String>,
        #[arg(long, value_enum, default_value = "contain")]
        fill: QiCutCliFrameFill,
    },
    /// Export the sequence as a looping palette-optimized animated GIF.
    ExportGif {
        #[arg(long, default_value = "QiCut.project.json")]
        project: PathBuf,
        #[arg(long)]
        sequence_id: String,
        /// Defaults to QiCut-export.gif.
        #[arg(long)]
        output_name: Option<String>,
        /// Optional delivery aspect ratio such as 16:9 or 9:16; defaults to native.
        #[arg(long)]
        frame: Option<String>,
        /// Fit with centered bars or crop to fill.
        #[arg(long, value_enum, default_value = "contain")]
        fill: QiCutCliFrameFill,
        /// Requested long edge in pixels (64-1920); fractional values round to even pixels.
        #[arg(long)]
        width: Option<f64>,
        /// Frames per second (1-50); fractional rates are supported.
        #[arg(long)]
        fps: Option<f64>,
        /// Inclusive timeline range start in microseconds; requires --to-us.
        #[arg(long)]
        from_us: Option<u64>,
        /// Exclusive timeline range end in microseconds; requires --from-us.
        #[arg(long)]
        to_us: Option<u64>,
        #[arg(long)]
        overwrite: bool,
    },
    /// Export the sequence's mixed audio bus to WAV, M4A, or MP3.
    ExportAudio {
        #[arg(long, default_value = "QiCut.project.json")]
        project: PathBuf,
        #[arg(long)]
        sequence_id: String,
        /// Defaults to QiCut-audio-mix.wav. The extension selects wav, m4a, or mp3.
        #[arg(long)]
        output_name: Option<String>,
        /// Inclusive timeline range start in microseconds; requires --to-us.
        #[arg(long)]
        from_us: Option<u64>,
        /// Exclusive timeline range end in microseconds; requires --from-us.
        #[arg(long)]
        to_us: Option<u64>,
        /// Normalize the mix to an integrated loudness target from -70 through -5 LUFS.
        #[arg(long = "loudness-lufs")]
        loudness_lufs: Option<f64>,
        #[arg(long)]
        overwrite: bool,
    },
    /// Export separate OpenFilm voice, music, SFX, and footage audio mixes.
    ExportAudioStems {
        #[arg(long, default_value = "QiCut.project.json")]
        project: PathBuf,
        #[arg(long)]
        sequence_id: String,
        /// Defaults to QiCut-audio-stems.wav. The extension selects wav, m4a, or mp3.
        #[arg(long)]
        output_base_name: Option<String>,
        /// Inclusive timeline range start in microseconds; requires --to-us.
        #[arg(long)]
        from_us: Option<u64>,
        /// Exclusive timeline range end in microseconds; requires --from-us.
        #[arg(long)]
        to_us: Option<u64>,
        /// Write one stem per audible timeline track instead of role groups.
        #[arg(long)]
        per_track: bool,
    },
    /// Export an editable NLE interchange document under project exports.
    ExportNle {
        #[arg(long, default_value = "QiCut.project.json")]
        project: PathBuf,
        #[arg(long)]
        sequence_id: String,
        #[arg(long, value_enum)]
        format: QiCutNleCliFormat,
        #[arg(long)]
        output_name: String,
        /// Link existing media instead of copying it into the XML package.
        #[arg(long)]
        link: bool,
        /// Required for single-track EDL exports only.
        #[arg(long)]
        track_id: Option<String>,
    },
    /// Convert the static media timeline in an OpenFilm film.html to a QiCut project.
    ImportOpenFilm {
        #[arg(long, default_value = "film.html")]
        film: PathBuf,
        #[arg(long)]
        project: Option<PathBuf>,
        #[arg(long)]
        project_id: Option<String>,
        #[arg(long)]
        name: Option<String>,
    },
    /// Import mapped tracks from a QiCut EDL bundle in project exports.
    ImportEdlBundle {
        #[arg(long, default_value = "QiCut.project.json")]
        project: PathBuf,
        #[arg(long)]
        sequence_id: String,
        #[arg(long)]
        file_name: String,
        /// UTF-8 JSON array of source_track_id and target_track_id mappings.
        #[arg(long)]
        mappings: PathBuf,
        #[arg(long, default_value = "edl_bundle")]
        id_prefix: String,
        #[arg(long)]
        operation_id: Option<String>,
        #[arg(long)]
        restore_track_states: bool,
    },
    /// Import a single CMX 3600 EDL into an existing track.
    ImportEdl {
        #[arg(long, default_value = "QiCut.project.json")]
        project: PathBuf,
        #[arg(long)]
        sequence_id: String,
        #[arg(long)]
        track_id: String,
        #[arg(long)]
        edl: PathBuf,
        #[arg(long, default_value = "edl")]
        clip_id_prefix: String,
        #[arg(long = "reel-map", value_name = "REEL=ASSET_ID")]
        reel_map: Vec<String>,
        #[arg(long)]
        operation_id: Option<String>,
    },
    /// Import one mapped xmeml v4 sequence into an existing QiCut sequence.
    ImportXmeml {
        #[arg(long, default_value = "QiCut.project.json")]
        project: PathBuf,
        #[arg(long)]
        sequence_id: String,
        #[arg(long)]
        xml: PathBuf,
        #[arg(long, default_value = "xmeml")]
        clip_id_prefix: String,
        #[arg(long = "asset-map", value_name = "FILE_ID=ASSET_ID")]
        asset_map: Vec<String>,
        #[arg(long = "track-map", value_name = "LANE=TRACK_ID")]
        track_map: Vec<String>,
        #[arg(long)]
        operation_id: Option<String>,
    },
    /// Import one mapped FCPXML 1.10 sequence into an existing QiCut sequence.
    ImportFcpxml {
        #[arg(long, default_value = "QiCut.project.json")]
        project: PathBuf,
        #[arg(long)]
        sequence_id: String,
        #[arg(long)]
        xml: PathBuf,
        /// Prefix used to create stable clip IDs for this import.
        #[arg(long, default_value = "fcpxml")]
        clip_id_prefix: String,
        /// Map an FCPXML asset resource ID to a registered QiCut asset ID; repeat as needed.
        #[arg(long = "asset-map", value_name = "RESOURCE_ID=ASSET_ID")]
        asset_map: Vec<String>,
        /// Map a primary/connected lane key to an existing QiCut track ID; repeat as needed.
        #[arg(long = "track-map", value_name = "LANE=TRACK_ID")]
        track_map: Vec<String>,
        /// Stable key for safe retries; QiCut generates one when omitted.
        #[arg(long)]
        operation_id: Option<String>,
    },
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum QiCutNleCliFormat {
    Fcpxml,
    Xmeml,
    Edl,
    EdlBundle,
}

#[derive(Debug, Subcommand)]
enum QiCutGetCommand {
    /// Search a configured Pexels or Pixabay service.
    StockSearch {
        #[arg(value_enum)]
        provider: QiCutStockProvider,
        #[arg(value_enum)]
        kind: QiCutStockKind,
        #[arg(long)]
        project: PathBuf,
        #[arg(long)]
        service_id: String,
        #[arg(long)]
        query: String,
        #[arg(long, default_value_t = 10, value_parser = clap::value_parser!(u32).range(1..=40))]
        limit: u32,
        /// Pixabay photo/illustration/all or video film/animation/all.
        #[arg(long)]
        media_type: Option<String>,
    },
    /// Import a selected stock result into the project.
    StockTake {
        #[arg(value_enum)]
        provider: QiCutStockProvider,
        #[arg(value_enum)]
        kind: QiCutStockKind,
        #[arg(long)]
        project: PathBuf,
        #[arg(long)]
        service_id: String,
        #[arg(long)]
        id: u64,
        #[arg(long)]
        asset_id: String,
        /// Original search phrase required for Pixabay.
        #[arg(long)]
        query: Option<String>,
        #[arg(long)]
        media_type: Option<String>,
        #[arg(long)]
        operation_id: Option<String>,
    },
    /// Search a user-selected local folder without network access.
    LocalSearch {
        #[arg(long)]
        root: PathBuf,
        #[arg(long, default_value = "")]
        query: String,
        /// Restrict results to video, audio, or image files.
        #[arg(long, value_enum)]
        kind: Option<QiCutCliAssetKind>,
        #[arg(long, default_value_t = 25)]
        limit: usize,
    },
    /// Search the embedded OpenFilm music/SFX/sticker catalog and QiCut's bundled CC0 sounds.
    LibrarySearch {
        #[arg(long, default_value = "")]
        query: String,
        /// Filter to music, sound/sfx, or sticker.
        #[arg(long)]
        kind: Option<String>,
        /// Rank music matches near this duration in seconds.
        #[arg(long, value_parser = clap::value_parser!(u64).range(1..=3600))]
        duration_seconds: Option<u64>,
        #[arg(long, default_value_t = 25)]
        limit: usize,
    },
    /// Copy a bundled QiCut CC0 sound or explicitly download a selected OpenFilm catalog asset.
    LibraryTake {
        #[arg(long, default_value = "QiCut.project.json")]
        project: PathBuf,
        #[arg(long)]
        library_asset_id: String,
        #[arg(long)]
        asset_id: String,
        /// Stable ID for safe retries; QiCut generates one when omitted.
        #[arg(long)]
        operation_id: Option<String>,
    },
    /// Copy one explicitly selected local media file into project-managed media.
    Import {
        #[arg(long, default_value = "QiCut.project.json")]
        project: PathBuf,
        #[arg(long)]
        path: PathBuf,
        #[arg(long)]
        asset_id: String,
        /// Stable ID for safe retries; QiCut generates one when omitted.
        #[arg(long)]
        operation_id: Option<String>,
    },
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum QiCutWebProvider {
    Brave,
    Keenable,
    Tavily,
}

#[derive(Debug, Subcommand)]
enum QiCutWebCommand {
    Search {
        #[arg(long)]
        project: PathBuf,
        #[arg(value_enum)]
        provider: QiCutWebProvider,
        #[arg(long)]
        service_id: String,
        #[arg(long = "query", required = true, num_args = 1..=32)]
        queries: Vec<String>,
        #[arg(long)]
        approve_cost: bool,
    },
    Fetch {
        #[arg(long)]
        project: PathBuf,
        #[arg(long = "url", required = true, num_args = 1..=32)]
        urls: Vec<String>,
    },
}

#[derive(Debug, Subcommand)]
enum QiCutGenerateCommand {
    /// Generate a video using the configured Google Gemini service.
    Video {
        #[arg(long)]
        project: PathBuf,
        #[arg(long)]
        service_id: String,
        #[arg(long)]
        asset_id: String,
        #[arg(long)]
        operation_id: String,
        #[arg(long)]
        prompt: String,
        #[arg(long, default_value = "720p")]
        resolution: String,
        #[arg(long)]
        duration_seconds: Option<u32>,
        #[arg(long)]
        aspect_ratio: Option<String>,
        #[arg(long)]
        first_frame_asset_id: Option<String>,
        #[arg(long)]
        last_frame_asset_id: Option<String>,
        #[arg(long)]
        reference_video_asset_id: Option<String>,
        #[arg(long = "reference-image")]
        reference_image_asset_ids: Vec<String>,
        #[arg(long)]
        approve_cost: bool,
    },
    /// Generate music or a sound effect through a configured provider.
    Audio {
        #[arg(long)]
        project: PathBuf,
        #[arg(long, value_enum)]
        kind: QiCutStockAudioKind,
        #[arg(long)]
        service_id: String,
        #[arg(long)]
        asset_id: String,
        #[arg(long)]
        operation_id: String,
        #[arg(long)]
        prompt: String,
        #[arg(long)]
        provider: Option<String>,
        #[arg(long)]
        model: Option<String>,
        #[arg(long)]
        duration_seconds: Option<f64>,
        #[arg(long)]
        approve_cost: bool,
    },
    /// Generate an image with a configured provider. This incurs provider charges.
    Image {
        #[arg(long)]
        project: PathBuf,
        #[arg(long)]
        service_id: String,
        #[arg(long)]
        model: String,
        #[arg(long)]
        prompt: String,
        #[arg(long)]
        asset_id: Option<String>,
        #[arg(long)]
        ratio: Option<String>,
        #[arg(long)]
        size: Option<String>,
        #[arg(long)]
        format: Option<String>,
        #[arg(long)]
        transparent: bool,
        /// Explicitly approve this billable request.
        #[arg(long)]
        approve_cost: bool,
    },
    /// Synthesize speech through a configured provider. This incurs provider charges.
    Speech {
        #[arg(long)]
        project: PathBuf,
        #[arg(long)]
        service_id: String,
        #[arg(long)]
        voice: String,
        #[arg(long)]
        text: String,
        #[arg(long)]
        provider: Option<String>,
        #[arg(long)]
        model: Option<String>,
        #[arg(long)]
        asset_id: Option<String>,
        #[arg(long)]
        format: Option<String>,
        /// Explicitly approve this billable request.
        #[arg(long)]
        approve_cost: bool,
    },
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum QiCutVideoJobProvider {
    Fal,
    Volcengine,
    Openrouter,
}

#[derive(Debug, Subcommand)]
enum QiCutVideoJobsCommand {
    /// Submit a billable asynchronous video generation.
    Submit {
        #[arg(long)]
        project: PathBuf,
        #[arg(value_enum)]
        provider: QiCutVideoJobProvider,
        #[arg(long)]
        service_id: String,
        #[arg(long)]
        model: String,
        #[arg(long)]
        prompt: String,
        #[arg(long)]
        duration_seconds: u32,
        #[arg(long)]
        resolution: Option<String>,
        #[arg(long)]
        aspect_ratio: Option<String>,
        #[arg(long)]
        first_frame_asset_id: Option<String>,
        #[arg(long)]
        last_frame_asset_id: Option<String>,
        #[arg(long = "reference-image")]
        reference_image_asset_ids: Vec<String>,
        /// Registered OpenRouter reference videos, in order. Repeat for multiple clips.
        #[arg(long = "reference-video")]
        reference_video_asset_ids: Vec<String>,
        /// Registered reference audio for supported OpenRouter models.
        #[arg(long = "reference-audio")]
        reference_audio_asset_ids: Vec<String>,
        #[arg(long)]
        operation_id: Option<String>,
        #[arg(long)]
        approve_cost: bool,
    },
    List {
        #[arg(long)]
        project: PathBuf,
        #[arg(value_enum)]
        provider: QiCutVideoJobProvider,
    },
    Status {
        #[arg(long)]
        project: PathBuf,
        #[arg(value_enum)]
        provider: QiCutVideoJobProvider,
        /// QiCut operation ID, or provider task ID for OpenRouter.
        #[arg(long)]
        job_id: String,
    },
    Take {
        #[arg(long)]
        project: PathBuf,
        #[arg(value_enum)]
        provider: QiCutVideoJobProvider,
        #[arg(long)]
        job_id: String,
        #[arg(long)]
        asset_id: String,
        #[arg(long)]
        operation_id: Option<String>,
    },
}

#[derive(Debug, Subcommand)]
enum QiCutImageJobsCommand {
    Submit {
        #[arg(long)]
        project: PathBuf,
        #[arg(long)]
        service_id: String,
        #[arg(long)]
        model: String,
        #[arg(long)]
        prompt: String,
        #[arg(long)]
        aspect_ratio: Option<String>,
        #[arg(long)]
        size: Option<String>,
        #[arg(long)]
        operation_id: String,
        #[arg(long)]
        approve_cost: bool,
    },
    List {
        #[arg(long)]
        project: PathBuf,
    },
    Status {
        #[arg(long)]
        project: PathBuf,
        #[arg(long)]
        operation_id: String,
    },
    Take {
        #[arg(long)]
        project: PathBuf,
        #[arg(long)]
        operation_id: String,
        #[arg(long)]
        asset_id: String,
        #[arg(long)]
        import_operation_id: Option<String>,
    },
}

#[derive(Debug, Clone, Copy, ValueEnum, Serialize)]
#[serde(rename_all = "snake_case")]
enum QiCutStockAudioKind {
    Music,
    SoundEffect,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum QiCutStockProvider {
    Pexels,
    Pixabay,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum QiCutStockKind {
    Photo,
    Video,
}

#[derive(Debug, Subcommand)]
enum QiCutPluginCliCommand {
    /// List bundled native workbench IDs.
    Catalog,
    /// List installed project plugins.
    List {
        #[arg(long, default_value = "QiCut.project.json")]
        project: PathBuf,
    },
    /// Install a bundled workbench without overwriting existing project content.
    InstallBuiltin {
        #[arg(long, default_value = "QiCut.project.json")]
        project: PathBuf,
        #[arg(long)]
        plugin_id: String,
    },
}

#[derive(Debug, Subcommand)]
enum QiCutCanvasCliCommand {
    /// List template IDs, versions, descriptions, and frame counts.
    Templates,
    /// Apply one built-in template to a project as an undoable revision.
    ApplyTemplate {
        #[arg(long, default_value = "QiCut.project.json")]
        project: PathBuf,
        #[arg(long)]
        template_id: String,
        #[arg(long)]
        board_id: String,
        #[arg(long)]
        board_name: Option<String>,
        /// Stable key for safe retries; QiCut generates one when omitted.
        #[arg(long)]
        operation_id: Option<String>,
    },
}

#[derive(Debug, Subcommand)]
enum QiCutGlobalSkillsCliCommand {
    /// List validated skills in the user-wide library.
    List,
    /// Print one user-wide skill's Markdown.
    Read { name: String },
    /// Install one validated Markdown file into the user-wide library.
    Install {
        name: String,
        #[arg(long, value_name = "SKILL_MD")]
        file: PathBuf,
    },
    /// Update one skill after comparing its current SHA-256 with the supplied value.
    Update {
        name: String,
        #[arg(long)]
        expected_sha256: String,
        #[arg(long, value_name = "SKILL_MD")]
        file: PathBuf,
    },
    /// Archive one skill after comparing its current SHA-256 with the supplied value.
    Uninstall {
        name: String,
        #[arg(long)]
        expected_sha256: String,
    },
    /// Discover, preview, or install pinned skills from the official OpenFilm catalog.
    Catalog {
        #[command(subcommand)]
        command: QiCutGlobalSkillCatalogCliCommand,
    },
}

#[derive(Debug, Subcommand)]
enum QiCutGlobalSkillCatalogCliCommand {
    /// Read the fixed official OpenFilm community index.
    List {
        #[arg(long)]
        refresh: bool,
    },
    /// Preview one exact skill revision from the catalog.
    Read {
        name: String,
        #[arg(long)]
        repo: String,
        #[arg(long)]
        commit: String,
    },
    /// Install one exact pinned catalog revision into the user-wide library.
    Install {
        name: String,
        #[arg(long)]
        repo: String,
        #[arg(long)]
        commit: String,
    },
    /// Update a catalog skill after comparing the installed content SHA-256.
    Update {
        name: String,
        #[arg(long)]
        repo: String,
        #[arg(long)]
        commit: String,
        #[arg(long)]
        expected_sha256: String,
    },
}

#[derive(Debug, Subcommand)]
enum QiCutServiceCliCommand {
    /// Show configured services without revealing any saved credential.
    List,
    /// Add a service. Read its optional key from the named environment variable and protect it with Windows DPAPI.
    Add {
        #[arg(long)]
        name: String,
        #[arg(long)]
        url: String,
        #[arg(long, default_value = "Authorization: Bearer {key}")]
        auth_header: String,
        #[arg(long, default_value = "")]
        note: String,
        #[arg(long)]
        key_env: Option<String>,
    },
    /// Replace service settings by ID; omitted key-env preserves its current protected credential.
    Update {
        #[arg(long)]
        id: String,
        #[arg(long)]
        name: String,
        #[arg(long)]
        url: String,
        #[arg(long, default_value = "Authorization: Bearer {key}")]
        auth_header: String,
        #[arg(long, default_value = "")]
        note: String,
        #[arg(long)]
        key_env: Option<String>,
        #[arg(long)]
        clear_key: bool,
    },
    /// Delete a configured service and its protected credential.
    Remove { id: String },
    /// Remove only a configured service's protected credential.
    RemoveKey { id: String },
}

#[derive(Debug, Subcommand)]
enum QiCutCliMcpCommand {
    /// List the tools exposed by the local QiCut MCP server for a project.
    Tools {
        /// A QiCut.project.json file or its containing project directory.
        #[arg(long, value_name = "PROJECT")]
        project: PathBuf,
    },
    /// Call one tool exposed by the local QiCut MCP server.
    Call {
        /// A QiCut.project.json file or its containing project directory.
        #[arg(long, value_name = "PROJECT")]
        project: PathBuf,
        /// MCP tool name returned by qicut mcp tools.
        #[arg(long)]
        tool: String,
        /// Tool arguments as a JSON object.
        #[arg(long, conflicts_with = "arguments_file")]
        arguments_json: Option<String>,
        /// Read tool arguments from a UTF-8 JSON file.
        #[arg(long, conflicts_with = "arguments_json")]
        arguments_file: Option<PathBuf>,
        /// Explicitly authorize a tool without a read-only annotation.
        #[arg(long)]
        yes: bool,
    },
    /// Manage local MCP servers launched directly over stdio.
    Stdio {
        #[command(subcommand)]
        command: QiCutCliMcpStdioCommand,
    },
}

#[derive(Debug, Subcommand)]
enum QiCutCliMcpStdioCommand {
    /// List trusted servers without revealing argument or environment values.
    List,
    /// Trust a native executable. Project plugin manifests can only refer to its ID.
    Add {
        #[arg(long)]
        id: String,
        #[arg(long)]
        name: String,
        #[arg(long)]
        command: PathBuf,
        /// Fixed process argument; repeat for multiple arguments.
        #[arg(long = "arg")]
        args: Vec<String>,
        /// Environment variable name to pass from the current user environment; repeat as needed.
        #[arg(long = "env")]
        environment: Vec<String>,
    },
    /// Remove one trusted server by ID.
    Remove { id: String },
}

#[derive(Clone, Copy, Debug, clap::ValueEnum)]
enum QiCutCliAssetKind {
    Video,
    Audio,
    Image,
}

impl From<QiCutCliAssetKind> for QiCutAssetKind {
    fn from(kind: QiCutCliAssetKind) -> Self {
        match kind {
            QiCutCliAssetKind::Video => Self::Video,
            QiCutCliAssetKind::Audio => Self::Audio,
            QiCutCliAssetKind::Image => Self::Image,
        }
    }
}

#[derive(Debug, Serialize)]
struct QiCutRuntimeTool {
    available: bool,
    version: Option<String>,
    configured_by: String,
}

struct QiCutLookRequest<'a> {
    manifest: &'a Path,
    sequence_id: Option<&'a str>,
    requested_times_us: &'a [u64],
    from_us: Option<u64>,
    to_us: Option<u64>,
    count: usize,
    output_name: &'a str,
    overwrite: bool,
}

struct QiCutCliRenderRequest<'a> {
    manifest: &'a Path,
    sequence_id: &'a str,
    output_name: Option<&'a str>,
    overwrite: bool,
    options: QiCutRenderOptions,
}

fn main() -> ExitCode {
    match std::thread::Builder::new()
        .name("qicut-cli-main".to_owned())
        .stack_size(8 * 1024 * 1024)
        .spawn(qicut_cli_main)
    {
        Ok(thread) => match thread.join() {
            Ok(code) => code,
            Err(_) => {
                eprintln!("QiCut CLI failed: its main thread panicked");
                ExitCode::FAILURE
            }
        },
        Err(error) => {
            eprintln!("QiCut CLI failed to start: {error}");
            ExitCode::FAILURE
        }
    }
}

#[tokio::main]
async fn qicut_cli_main() -> ExitCode {
    match qicut_run(QiCutCli::parse()).await {
        Ok(code) => code,
        Err(error) => {
            eprintln!("QiCut CLI failed: {error}");
            ExitCode::FAILURE
        }
    }
}

fn qicut_run(cli: QiCutCli) -> Pin<Box<dyn Future<Output = anyhow::Result<ExitCode>>>> {
    Box::pin(async move {
        match cli.command {
            QiCutCliCommand::Doctor => qicut_doctor(),
            QiCutCliCommand::Prompt => {
                print!("{}", qicut_guides::QICUT_SYSTEM_PROMPT);
                Ok(ExitCode::SUCCESS)
            }
            QiCutCliCommand::Skills => {
                print!("{}", qicut_guides::QICUT_SKILL_INDEX);
                Ok(ExitCode::SUCCESS)
            }
            QiCutCliCommand::Skill { name } => match qicut_guides::qicut_skill(&name) {
                Some(skill) => {
                    print!("{skill}");
                    Ok(ExitCode::SUCCESS)
                }
                None => {
                    eprintln!("Unknown QiCut skill: {name}. Run `qicut skills` to list skills.");
                    Ok(ExitCode::from(2))
                }
            },
            QiCutCliCommand::GlobalSkills { command } => qicut_global_skills_cli(command),
            QiCutCliCommand::Get { command } => qicut_get(command).await,
            QiCutCliCommand::Web { command } => qicut_web_cli(command).await,
            QiCutCliCommand::ImportSubtitles { project, sequence_id, track_id, file, language, label, operation_id } => {
                const MAX_BYTES: u64 = 1 << 20;
                let mut text = String::new();
                std::fs::File::open(file)?.take(MAX_BYTES + 1).read_to_string(&mut text)?;
                anyhow::ensure!(text.len() <= MAX_BYTES as usize, "subtitle input exceeds 1 MiB");
                qicut_mcp_cli_direct(&project, "caption.import_subtitles", json!({
                    "sequence_id": sequence_id, "track_id": track_id, "text": text,
                    "language": language, "label": label,
                    "operation_id": operation_id.unwrap_or_else(qicut_new_operation_id)
                })).await
            }
            QiCutCliCommand::ExportSubtitles { project, sequence_id, track_id, output_name } => {
                qicut_export_subtitles_cli(&project, &sequence_id, &track_id, &output_name)
            }
            QiCutCliCommand::Generate { command } => qicut_generate_cli(command).await,
            QiCutCliCommand::VideoJobs { command } => qicut_video_jobs_cli(command).await,
            QiCutCliCommand::ImageJobs { command } => qicut_image_jobs_cli(command).await,
            QiCutCliCommand::Transcribe { project, service_id, asset_id, model, provider, language, prompt } => {
                qicut_mcp_cli_direct(&project, "audio.transcribe", json!({"service_id": service_id, "asset_id": asset_id, "model": model, "provider": provider, "language": language, "prompt": prompt})).await
            }
            QiCutCliCommand::Service { command } => qicut_service_cli(command),
            QiCutCliCommand::Mcp { command } => qicut_mcp_cli(command).await,
            QiCutCliCommand::Plugin { command } => qicut_plugin_cli(command),
            QiCutCliCommand::Canvas { command } => qicut_canvas_cli(command),
            QiCutCliCommand::Open { project } => qicut_open(&project),
            QiCutCliCommand::Inspect { project } => qicut_inspect(&project),
            QiCutCliCommand::Validate { project } => qicut_validate(&project),
            QiCutCliCommand::PackageExport { project, package } => {
                qicut_package_export(&project, &package)
            }
            QiCutCliCommand::PackageImport {
                package,
                destination,
            } => qicut_package_import(&package, &destination),
            QiCutCliCommand::AnalyzeAudio {
                project,
                sequence_id,
                from_us,
                to_us,
            } => qicut_audio_loudness(&project, &sequence_id, from_us, to_us).await,
            QiCutCliCommand::Preview {
                project,
                sequence_id,
                time_us,
                output_name,
                overwrite,
            } => qicut_preview(&project, &sequence_id, time_us, &output_name, overwrite).await,
            QiCutCliCommand::Look {
                project,
                sequence_id,
                time_us,
                from_us,
                to_us,
                count,
                output_name,
                overwrite,
            } => {
                qicut_look(QiCutLookRequest {
                    manifest: &project,
                    sequence_id: sequence_id.as_deref(),
                    requested_times_us: &time_us,
                    from_us,
                    to_us,
                    count,
                    output_name: &output_name,
                    overwrite,
                })
                .await
            }
            QiCutCliCommand::Render {
                project,
                sequence_id,
                output_name,
                alpha,
                four_k,
                scale,
                from_us,
                to_us,
                blur,
                samples,
                shutter,
                loudness_lufs,
                video_codec,
                quality,
                bitrate,
                maxrate,
                no_audio,
                overwrite,
            } => {
                qicut_render(QiCutCliRenderRequest {
                    manifest: &project,
                    sequence_id: &sequence_id,
                    output_name: output_name.as_deref(),
                    overwrite,
                    options: QiCutRenderOptions {
                        alpha,
                        video_codec: video_codec.into(),
                        scale,
                        four_k,
                        from_us,
                        to_us,
                        motion_blur: blur,
                        samples,
                        shutter,
                        loudness_lufs,
                        quality: quality.map(Into::into),
                        bitrate,
                        maxrate,
                        include_audio: Some(!no_audio),
                    },
                })
                .await
            }
            QiCutCliCommand::ExportStill {
                project,
                sequence_id,
                output_name,
                at_us,
                short_edge,
                frame,
                fill,
                overwrite,
            } => {
                qicut_export_still(
                    &project,
                    &sequence_id,
                    output_name.as_deref(),
                    QiCutStillExportOptions {
                        at_us,
                        short_edge,
                        frame,
                        fill: match fill {
                            QiCutCliFrameFill::Contain => QiCutFrameFill::Contain,
                            QiCutCliFrameFill::Cover => QiCutFrameFill::Cover,
                        },
                    },
                    overwrite,
                )
                .await
            }
            QiCutCliCommand::ExportStills {
                project,
                sequence_id,
                output_name,
                at_us,
                format,
                delivery,
                short_edge,
                frame,
                fill,
            } => {
                qicut_export_stills(
                    &project,
                    &sequence_id,
                    &output_name,
                    QiCutStillBatchExportOptions {
                        at_us,
                        short_edge,
                        frame,
                        fill: match fill {
                            QiCutCliFrameFill::Contain => QiCutFrameFill::Contain,
                            QiCutCliFrameFill::Cover => QiCutFrameFill::Cover,
                        },
                        format: match format {
                            QiCutCliStillFormat::Png => QiCutStillFormat::Png,
                            QiCutCliStillFormat::Jpg => QiCutStillFormat::Jpg,
                        },
                        delivery: match delivery {
                            QiCutCliStillSetDelivery::Zip => QiCutStillSetDelivery::Zip,
                            QiCutCliStillSetDelivery::Files => QiCutStillSetDelivery::Files,
                            QiCutCliStillSetDelivery::Pdf => QiCutStillSetDelivery::Pdf,
                            QiCutCliStillSetDelivery::Pptx => QiCutStillSetDelivery::Pptx,
                        },
                    },
                )
                .await
            }
            QiCutCliCommand::ExportGif {
                project,
                sequence_id,
                output_name,
                frame,
                fill,
                width,
                fps,
                from_us,
                to_us,
                overwrite,
            } => {
                qicut_export_gif(
                    &project,
                    &sequence_id,
                    output_name.as_deref(),
                    QiCutGifExportOptions {
                        frame,
                        fill: match fill {
                            QiCutCliFrameFill::Contain => QiCutFrameFill::Contain,
                            QiCutCliFrameFill::Cover => QiCutFrameFill::Cover,
                        },
                        width,
                        fps,
                        from_us,
                        to_us,
                    },
                    overwrite,
                )
                .await
            }
            QiCutCliCommand::ExportAudio {
                project,
                sequence_id,
                output_name,
                from_us,
                to_us,
                loudness_lufs,
                overwrite,
            } => {
                qicut_export_audio(
                    &project,
                    &sequence_id,
                    output_name.as_deref(),
                    from_us,
                    to_us,
                    loudness_lufs,
                    overwrite,
                )
                .await
            }
            QiCutCliCommand::ExportAudioStems {
                project,
                sequence_id,
                output_base_name,
                from_us,
                to_us,
                per_track,
            } => {
                qicut_export_audio_stems(
                    &project,
                    &sequence_id,
                    output_base_name.as_deref(),
                    from_us,
                    to_us,
                    per_track,
                )
                .await
            }
            QiCutCliCommand::ImportOpenFilm {
                film,
                project,
                project_id,
                name,
            } => {
                qicut_import_openfilm(
                    &film,
                    project.as_deref(),
                    project_id.as_deref(),
                    name.as_deref(),
                )
                .await
            }
            QiCutCliCommand::ImportEdlBundle { project, sequence_id, file_name, mappings, id_prefix, operation_id, restore_track_states } => {
                const MAX_BYTES: u64 = 2 << 20;
                let mut contents = String::new();
                std::fs::File::open(mappings)?.take(MAX_BYTES + 1).read_to_string(&mut contents)?;
                anyhow::ensure!(contents.len() <= MAX_BYTES as usize, "mapping input exceeds 2 MiB");
                let tracks: Vec<serde_json::Value> = serde_json::from_str(&contents)?;
                anyhow::ensure!((1..=256).contains(&tracks.len()), "expected 1 to 256 track mappings");
                qicut_mcp_cli_direct(&project, "nle.import_edl_bundle", json!({
                    "sequence_id": sequence_id, "file_name": file_name, "tracks": tracks,
                    "id_prefix": id_prefix, "restore_track_states": restore_track_states,
                    "operation_id": operation_id.unwrap_or_else(qicut_new_operation_id)
                })).await
            }
            QiCutCliCommand::ImportEdl { project, sequence_id, track_id, edl, clip_id_prefix, reel_map, operation_id } => {
                const MAX_BYTES: u64 = 2 << 20;
                let mut contents = String::new();
                std::fs::File::open(edl)?.take(MAX_BYTES + 1).read_to_string(&mut contents)?;
                anyhow::ensure!(contents.len() <= MAX_BYTES as usize, "EDL input exceeds 2 MiB");
                qicut_mcp_cli_direct(&project, "nle.import_edl", json!({
                    "sequence_id": sequence_id, "track_id": track_id, "edl": contents,
                    "clip_id_prefix": clip_id_prefix, "reel_asset_map": qicut_parse_cli_id_map(&reel_map, "reel-map")?,
                    "operation_id": operation_id.unwrap_or_else(qicut_new_operation_id)
                })).await
            }
            QiCutCliCommand::ExportNle { project, sequence_id, format, output_name, link, track_id } => {
                let (tool, xml) = match format {
                    QiCutNleCliFormat::Fcpxml => ("nle.export_fcpxml", true),
                    QiCutNleCliFormat::Xmeml => ("nle.export_xmeml", true),
                    QiCutNleCliFormat::Edl => ("nle.export_edl", false),
                    QiCutNleCliFormat::EdlBundle => ("nle.export_edl_bundle", false),
                };
                anyhow::ensure!(xml || !link, "--link applies only to XML exports");
                anyhow::ensure!(matches!(format, QiCutNleCliFormat::Edl) == track_id.is_some(), "--track-id is required only for single-track EDL exports");
                let mut arguments = json!({"sequence_id": sequence_id, "output_name": output_name});
                if xml { arguments["media"] = json!(if link { "link" } else { "copy" }); }
                if let Some(track_id) = track_id { arguments["track_id"] = json!(track_id); }
                qicut_mcp_cli_direct(&project, tool, arguments).await
            }
            QiCutCliCommand::ImportXmeml { project, sequence_id, xml, clip_id_prefix, asset_map, track_map, operation_id } => {
                const MAX_BYTES: u64 = 4 << 20;
                let mut contents = String::new();
                std::fs::File::open(xml)?.take(MAX_BYTES + 1).read_to_string(&mut contents)?;
                anyhow::ensure!(contents.len() <= MAX_BYTES as usize, "xmeml input exceeds 4 MiB");
                qicut_mcp_cli_direct(&project, "nle.import_xmeml", json!({
                    "sequence_id": sequence_id, "xmeml": contents, "clip_id_prefix": clip_id_prefix,
                    "asset_map": qicut_parse_cli_id_map(&asset_map, "asset-map")?,
                    "track_map": qicut_parse_cli_id_map(&track_map, "track-map")?,
                    "operation_id": operation_id.unwrap_or_else(qicut_new_operation_id)
                })).await
            }
            QiCutCliCommand::ImportFcpxml {
                project,
                sequence_id,
                xml,
                clip_id_prefix,
                asset_map,
                track_map,
                operation_id,
            } => qicut_import_fcpxml(
                &project,
                &sequence_id,
                &xml,
                &clip_id_prefix,
                &asset_map,
                &track_map,
                operation_id.as_deref(),
            ),
        }
    })
}

fn qicut_plugin_cli(command: QiCutPluginCliCommand) -> anyhow::Result<ExitCode> {
    let result = match command {
        QiCutPluginCliCommand::Catalog => {
            json!({"workbenches": qicut_project_plugins::QICUT_BUILTIN_WORKBENCHES})
        }
        QiCutPluginCliCommand::List { project } => {
            let manifest = qicut_manifest_path(&project)?;
            let root = manifest
                .parent()
                .context("project manifest has no parent")?;
            let services = QiCutServiceStore::for_current_user()?.list()?;
            let listing = qicut_project_plugins::qicut_list_project_plugins(root, &services)
                .map_err(anyhow::Error::msg)?;
            json!({"plugins": listing.plugins, "truncated": listing.truncated})
        }
        QiCutPluginCliCommand::InstallBuiltin { project, plugin_id } => {
            let manifest = qicut_manifest_path(&project)?;
            let root = manifest
                .parent()
                .context("project manifest has no parent")?;
            qicut_project_plugins::qicut_install_builtin_workbench(root, &plugin_id)
                .map_err(anyhow::Error::msg)?
        }
    };
    println!("{}", serde_json::to_string_pretty(&result)?);
    Ok(ExitCode::SUCCESS)
}

fn qicut_canvas_cli(command: QiCutCanvasCliCommand) -> anyhow::Result<ExitCode> {
    match command {
        QiCutCanvasCliCommand::Templates => {
            println!(
                "{}",
                serde_json::to_string_pretty(&json!({
                    "product": "QiCut",
                    "templates": qicut_canvas_template_catalog(),
                }))?
            );
            Ok(ExitCode::SUCCESS)
        }
        QiCutCanvasCliCommand::ApplyTemplate {
            project,
            template_id,
            board_id,
            board_name,
            operation_id,
        } => {
            let manifest = qicut_manifest_path(&project)?;
            let store = QiCutProjectStore::open(&manifest)?;
            let snapshot = store.snapshot()?;
            let board = qicut_build_canvas_template(&template_id, &board_id, board_name.as_deref())
                .map_err(anyhow::Error::msg)?;
            let applied_board = json!({
                "board_id": board.id,
                "board_name": board.name,
                "template_id": template_id,
            });
            let operation_id = operation_id.unwrap_or_else(qicut_new_operation_id);
            let mutation = store.apply(
                &operation_id,
                snapshot.revision,
                QiCutEditCommand::CreateCanvasBoard { board },
            )?;
            println!(
                "{}",
                serde_json::to_string_pretty(&json!({
                    "product": "QiCut",
                    "operation_id": operation_id,
                    "mutation": mutation,
                    "board": applied_board,
                }))?
            );
            Ok(ExitCode::SUCCESS)
        }
    }
}

fn qicut_import_fcpxml(
    project_path: &Path,
    sequence_id: &str,
    xml_path: &Path,
    clip_id_prefix: &str,
    asset_entries: &[String],
    track_entries: &[String],
    requested_operation_id: Option<&str>,
) -> anyhow::Result<ExitCode> {
    const QICUT_CLI_FCPXML_MAX_BYTES: u64 = 4 << 20;
    let manifest = qicut_manifest_path(project_path)?;
    let store = QiCutProjectStore::open(&manifest)?;
    let snapshot = store.snapshot()?;
    let metadata = std::fs::metadata(xml_path)?;
    if metadata.len() > QICUT_CLI_FCPXML_MAX_BYTES {
        anyhow::bail!("FCPXML input exceeds 4 MiB");
    }
    let file = std::fs::File::open(xml_path)?;
    let mut limited = file.take(QICUT_CLI_FCPXML_MAX_BYTES + 1);
    let mut xml = String::new();
    limited.read_to_string(&mut xml)?;
    if xml.len() > QICUT_CLI_FCPXML_MAX_BYTES as usize {
        anyhow::bail!("FCPXML input exceeds 4 MiB");
    }
    let asset_map = qicut_parse_cli_id_map(asset_entries, "asset-map")?;
    let track_map = qicut_parse_cli_id_map(track_entries, "track-map")?;
    let imported = qicut_mcp::qicut_fcpxml_import::qicut_import_fcpxml(
        &snapshot,
        sequence_id,
        clip_id_prefix,
        &xml,
        &asset_map,
        &track_map,
    )
    .map_err(anyhow::Error::msg)?;
    let imported_clip_ids = imported
        .batches
        .iter()
        .flat_map(|batch| batch.clips.iter().map(|clip| clip.id.clone()))
        .collect::<Vec<_>>();
    let imported_track_ids = imported
        .batches
        .iter()
        .map(|batch| batch.track_id.clone())
        .collect::<Vec<_>>();
    let imported_caption_ids = imported
        .caption_batches
        .iter()
        .flat_map(|batch| batch.captions.iter().map(|caption| caption.id.clone()))
        .collect::<Vec<_>>();
    let imported_caption_track_ids = imported
        .caption_batches
        .iter()
        .map(|batch| batch.track_id.clone())
        .collect::<Vec<_>>();
    let imported_transition_ids = imported
        .transitions
        .iter()
        .map(|transition| transition.transition_id.clone())
        .collect::<Vec<_>>();
    let operation_id = requested_operation_id.map_or_else(qicut_new_operation_id, str::to_owned);
    let command = QiCutEditCommand::AddTimelineContentToTracks {
        sequence_id: sequence_id.to_owned(),
        clip_batches: imported
            .batches
            .into_iter()
            .map(|batch| qicut_core::QiCutTrackClipBatch {
                track_id: batch.track_id,
                clips: batch.clips,
            })
            .collect(),
        caption_batches: imported
            .caption_batches
            .into_iter()
            .map(|batch| QiCutTrackCaptionBatch {
                track_id: batch.track_id,
                captions: batch.captions,
                styles: batch.styles,
                document_header: None,
                notes: Vec::new(),
                regions: Vec::new(),
                language: None,
                label: None,
            })
            .collect(),
        transition_batches: imported
            .transitions
            .into_iter()
            .map(|transition| QiCutTrackTransitionBatch {
                transition_id: transition.transition_id,
                kind: transition.kind,
                first_clip_id: transition.first_clip_id,
                second_clip_id: transition.second_clip_id,
                duration_us: transition.duration_us,
            })
            .collect(),
    };
    let mutation = store.apply(&operation_id, snapshot.revision, command)?;
    println!(
        "{}",
        serde_json::to_string_pretty(&json!({
            "product": "QiCut",
            "format": "fcpxml_1_10",
            "operation_id": operation_id,
            "mutation": mutation,
            "imported_clip_ids": imported_clip_ids,
            "imported_track_ids": imported_track_ids,
            "imported_caption_ids": imported_caption_ids,
            "imported_caption_track_ids": imported_caption_track_ids,
            "imported_transition_ids": imported_transition_ids,
            "clip_count": imported.imported_clip_count,
            "caption_count": imported.imported_caption_count,
            "transition_count": imported.imported_transition_count,
            "frame_rate": imported.frame_rate,
            "diagnostics": imported.diagnostics
        }))?
    );
    Ok(ExitCode::SUCCESS)
}

fn qicut_parse_cli_id_map(
    entries: &[String],
    map_name: &str,
) -> anyhow::Result<BTreeMap<String, String>> {
    let mut map = BTreeMap::new();
    for entry in entries {
        let (key, value) = entry
            .split_once('=')
            .ok_or_else(|| anyhow::anyhow!("{map_name} entries must use KEY=VALUE syntax"))?;
        if key.is_empty()
            || value.is_empty()
            || map.insert(key.to_owned(), value.to_owned()).is_some()
        {
            anyhow::bail!("{map_name} keys and values must be nonempty and keys must be unique");
        }
    }
    Ok(map)
}

async fn qicut_get(command: QiCutGetCommand) -> anyhow::Result<ExitCode> {
    match command {
        QiCutGetCommand::StockSearch {
            provider,
            kind,
            project,
            service_id,
            query,
            limit,
            media_type,
        } => {
            anyhow::ensure!(
                media_type.is_none() || matches!(provider, QiCutStockProvider::Pixabay),
                "--media-type is only supported for Pixabay"
            );
            let (snapshot, mut client, server) = qicut_mcp_local_connect(&project).await?;
            let tool = match (provider, kind) {
                (QiCutStockProvider::Pexels, QiCutStockKind::Photo) => "media.pexels_photo_search",
                (QiCutStockProvider::Pexels, QiCutStockKind::Video) => "media.pexels_video_search",
                (QiCutStockProvider::Pixabay, QiCutStockKind::Photo) => {
                    "media.pixabay_photo_search"
                }
                (QiCutStockProvider::Pixabay, QiCutStockKind::Video) => {
                    "media.pixabay_video_search"
                }
            };
            let mut arguments = json!({"project_id": snapshot.project_id, "service_id": service_id, "query": query, "limit": limit});
            if let Some(value) = media_type {
                let key = match kind {
                    QiCutStockKind::Photo => "image_type",
                    QiCutStockKind::Video => "video_type",
                };
                arguments[key] = json!(value);
            }
            let result = qicut_mcp_local_tool_call(&mut client, tool, arguments).await;
            let output = qicut_mcp_local_close(client, server, result).await?;
            println!("{}", serde_json::to_string_pretty(&output)?);
            Ok(ExitCode::SUCCESS)
        }
        QiCutGetCommand::StockTake {
            provider,
            kind,
            project,
            service_id,
            id,
            asset_id,
            query,
            media_type,
            operation_id,
        } => {
            anyhow::ensure!(
                media_type.is_none() || matches!(provider, QiCutStockProvider::Pixabay),
                "--media-type is only supported for Pixabay"
            );
            anyhow::ensure!(
                !matches!(provider, QiCutStockProvider::Pixabay)
                    || query
                        .as_deref()
                        .is_some_and(|value| !value.trim().is_empty()),
                "Pixabay requires the original --query"
            );
            let (snapshot, mut client, server) = qicut_mcp_local_connect(&project).await?;
            let tool = match (provider, kind) {
                (QiCutStockProvider::Pexels, QiCutStockKind::Photo) => "media.pexels_photo_take",
                (QiCutStockProvider::Pexels, QiCutStockKind::Video) => "media.pexels_video_take",
                (QiCutStockProvider::Pixabay, QiCutStockKind::Photo) => "media.pixabay_photo_take",
                (QiCutStockProvider::Pixabay, QiCutStockKind::Video) => "media.pixabay_video_take",
            };
            let mut arguments = json!({"project_id": snapshot.project_id, "service_id": service_id, "asset_id": asset_id, "expected_revision": snapshot.revision, "operation_id": operation_id.unwrap_or_else(qicut_new_operation_id)});
            let id_key = match kind {
                QiCutStockKind::Photo => "photo_id",
                QiCutStockKind::Video => "video_id",
            };
            arguments[id_key] = json!(id);
            if matches!(provider, QiCutStockProvider::Pixabay) {
                arguments["query"] = json!(query);
                let key = match kind {
                    QiCutStockKind::Photo => "image_type",
                    QiCutStockKind::Video => "video_type",
                };
                arguments[key] = json!(media_type);
            }
            let result = qicut_mcp_local_tool_call(&mut client, tool, arguments).await;
            let output = qicut_mcp_local_close(client, server, result).await?;
            println!("{}", serde_json::to_string_pretty(&output)?);
            Ok(ExitCode::SUCCESS)
        }
        QiCutGetCommand::LocalSearch {
            root,
            query,
            kind,
            limit,
        } => {
            let results = qicut_search_local_media(root, &query, kind.map(Into::into), limit)?;
            println!("{}", serde_json::to_string_pretty(&results)?);
            Ok(ExitCode::SUCCESS)
        }
        QiCutGetCommand::LibrarySearch {
            query,
            kind,
            duration_seconds,
            limit,
        } => {
            let builtin_results = if kind
                .as_deref()
                .is_none_or(|value| matches!(value.to_ascii_lowercase().as_str(), "sound" | "sfx"))
            {
                qicut_search_builtin_sounds(&query, limit)?
            } else {
                Vec::new()
            };
            let openfilm_results = if query.trim().is_empty() {
                Vec::new()
            } else {
                qicut_search_openfilm_library(&query, kind.as_deref(), duration_seconds, limit)?
            };
            println!(
                "{}",
                serde_json::to_string_pretty(&json!({
                    "library": "OpenFilm catalog plus qicut://library/cc0",
                    "openfilm_result_count": openfilm_results.len(),
                    "openfilm_results": openfilm_results,
                    "qicut_bundled_cc0_sound_results": builtin_results
                }))?
            );
            Ok(ExitCode::SUCCESS)
        }
        QiCutGetCommand::LibraryTake {
            project,
            library_asset_id,
            asset_id,
            operation_id,
        } => {
            let manifest = qicut_manifest_path(&project)?;
            let store = QiCutProjectStore::open(&manifest)?;
            let snapshot = store.snapshot()?;
            let operation_id = operation_id.unwrap_or_else(qicut_new_operation_id);
            if let Some(sound) = qicut_builtin_sound(&library_asset_id).copied() {
                let mut temporary = tempfile::Builder::new()
                    .prefix("QiCut-Library-")
                    .suffix(".m4a")
                    .tempfile()?;
                temporary.write_all(sound.data)?;
                temporary.as_file().sync_all()?;
                let (asset, mutation) = store.import_media_file_with_provenance(
                    temporary.path(),
                    QiCutMediaImportRequest {
                        media_dimensions: None,
                        media_probe: None,
                        asset_id,
                        kind: QiCutAssetKind::Audio,
                        duration_us: Some(sound.duration_us),
                        expected_revision: snapshot.revision,
                        operation_id,
                        provenance: Some(QiCutAssetProvenance {
                            source: format!("qicut://library/cc0/{}", sound.id),
                            license: Some(sound.license.to_owned()),
                            attribution: Some("QiCut bundled CC0 sound library".to_owned()),
                            generation: None,
                        }),
                    },
                )?;
                println!(
                    "{}",
                    serde_json::to_string_pretty(&json!({
                        "asset": asset,
                        "mutation": mutation,
                        "library_asset_id": sound.id,
                        "license": sound.license,
                        "copied": true,
                        "representation": "audio_file"
                    }))?
                );
                return Ok(ExitCode::SUCCESS);
            }
            let library_item = qicut_openfilm_library_item(&library_asset_id).ok_or_else(|| {
                anyhow::anyhow!("OpenFilm library asset was not found: {library_asset_id}")
            })?;
            if library_item.animated {
                let rendered = qicut_render_openfilm_animated_sticker(&library_item.id, 30)?;
                let (asset, mutation) = store.import_media_file_with_provenance(
                    &rendered.path,
                    QiCutMediaImportRequest {
                        media_dimensions: None,
                        media_probe: None,
                        asset_id,
                        kind: QiCutAssetKind::Video,
                        duration_us: Some(rendered.duration_us),
                        expected_revision: snapshot.revision,
                        operation_id,
                        provenance: Some(QiCutAssetProvenance {
                            source: format!("qicut://library/openfilm/{}", library_item.id),
                            license: Some(library_item.license.clone()),
                            attribution: Some("OpenFilm animated sticker library".to_owned()),
                            generation: None,
                        }),
                    },
                )?;
                println!(
                    "{}",
                    serde_json::to_string_pretty(&json!({
                        "asset": asset,
                        "mutation": mutation,
                        "library_asset_id": library_item.id,
                        "category": library_item.category,
                        "license": library_item.license,
                        "copied": true,
                        "representation": "transparent_qtrle_alpha_video",
                        "width": rendered.width,
                        "height": rendered.height,
                        "frame_rate": rendered.frame_rate,
                        "duration_us": rendered.duration_us
                    }))?
                );
                return Ok(ExitCode::SUCCESS);
            }
            let take_path = library_item.take_path.as_deref().ok_or_else(|| {
                anyhow::anyhow!("OpenFilm catalog entry cannot be taken as a supported media file")
            })?;
            let downloaded = qicut_fetch_openfilm_library_file(take_path, 64 << 20)?;
            let extension = Path::new(take_path)
                .extension()
                .and_then(|value| value.to_str())
                .unwrap_or_default();
            let mut temporary = tempfile::Builder::new()
                .prefix("QiCut-OpenFilm-Library-")
                .suffix(&format!(".{extension}"))
                .tempfile()?;
            temporary.write_all(&downloaded.bytes)?;
            temporary.as_file().sync_all()?;
            let analysis =
                qicut_analyze_media_import(&QiCutMediaProbe::from_environment(), temporary.path())
                    .await?;
            let expected_kind = if library_item.category == "sticker" {
                QiCutAssetKind::Image
            } else {
                QiCutAssetKind::Audio
            };
            if analysis.kind != expected_kind {
                anyhow::bail!(
                    "OpenFilm catalog expected {expected_kind:?}, downloaded media probes as {:?}",
                    analysis.kind
                );
            }
            if expected_kind == QiCutAssetKind::Image {
                let dimensions = analysis
                    .media_info
                    .video_streams
                    .first()
                    .and_then(|stream| stream.width.zip(stream.height))
                    .ok_or_else(|| anyhow::anyhow!("sticker PNG has no readable dimensions"))?;
                if dimensions.0 > 16_384
                    || dimensions.1 > 16_384
                    || u64::from(dimensions.0) * u64::from(dimensions.1) > 100_000_000
                {
                    anyhow::bail!("sticker PNG exceeds QiCut's image dimension limits");
                }
            }
            let representation = if expected_kind == QiCutAssetKind::Image {
                "static_png_poster"
            } else {
                "audio_file"
            };
            let provenance = QiCutAssetProvenance {
                source: format!("qicut://library/openfilm/{}", library_item.id),
                license: Some(library_item.license.clone()),
                attribution: (library_item.category == "sticker")
                    .then(|| "Microsoft Fluent Emoji (MIT License)".to_owned()),
                generation: None,
            };
            let (asset, mutation) = store.import_media_file_with_provenance(
                temporary.path(),
                QiCutMediaImportRequest {
                    media_dimensions: analysis.media_info.video_streams.first().and_then(
                        |stream| {
                            stream
                                .width
                                .zip(stream.height)
                                .map(|(width, height)| QiCutAssetDimensions { width, height })
                        },
                    ),
                    media_probe: Some((&analysis.media_info).into()),
                    asset_id,
                    kind: analysis.kind,
                    duration_us: analysis.duration_us,
                    expected_revision: snapshot.revision,
                    operation_id,
                    provenance: Some(provenance),
                },
            )?;
            println!(
                "{}",
                serde_json::to_string_pretty(&json!({
                    "asset": asset,
                    "mutation": mutation,
                    "library_asset_id": library_item.id,
                    "category": library_item.category,
                    "license": library_item.license,
                    "media_info": analysis.media_info,
                    "copied": true,
                    "representation": representation
                }))?
            );
            Ok(ExitCode::SUCCESS)
        }
        QiCutGetCommand::Import {
            project,
            path,
            asset_id,
            operation_id,
        } => {
            let manifest = qicut_manifest_path(&project)?;
            let store = QiCutProjectStore::open(&manifest)?;
            let source_path = store.canonicalize_local_media_source(path)?;
            let analysis =
                qicut_analyze_media_import(&QiCutMediaProbe::from_environment(), &source_path)
                    .await?;
            let snapshot = store.snapshot()?;
            let operation_id = operation_id.unwrap_or_else(qicut_new_operation_id);
            let media_dimensions = analysis
                .media_info
                .video_streams
                .first()
                .and_then(|stream| {
                    stream
                        .width
                        .zip(stream.height)
                        .map(|(width, height)| QiCutAssetDimensions { width, height })
                });
            let (asset, mutation) = store.import_media_file_with_provenance(
                source_path,
                QiCutMediaImportRequest {
                    media_dimensions,
                    media_probe: Some((&analysis.media_info).into()),
                    asset_id,
                    kind: analysis.kind,
                    duration_us: analysis.duration_us,
                    expected_revision: snapshot.revision,
                    operation_id,
                    provenance: None,
                },
            )?;
            println!(
                "{}",
                serde_json::to_string_pretty(&json!({
                    "asset": asset,
                    "mutation": mutation,
                    "media_info": analysis.media_info
                }))?
            );
            Ok(ExitCode::SUCCESS)
        }
    }
}

fn qicut_manifest_path(project: &Path) -> anyhow::Result<PathBuf> {
    let manifest = if project.is_dir() {
        project.join(qicut_core::QICUT_MANIFEST_NAME)
    } else {
        project.to_path_buf()
    };
    Ok(std::fs::canonicalize(manifest)?)
}

fn qicut_new_operation_id() -> String {
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_micros();
    format!("qicut-cli-{}-{timestamp}", std::process::id())
}

fn qicut_global_skills_cli(command: QiCutGlobalSkillsCliCommand) -> anyhow::Result<ExitCode> {
    let value = match command {
        QiCutGlobalSkillsCliCommand::List => {
            let listing = qicut_mcp::qicut_global_skills::qicut_global_skill_list()
                .map_err(anyhow::Error::msg)?;
            serde_json::to_value(listing)?
        }
        QiCutGlobalSkillsCliCommand::Read { name } => {
            let skill = qicut_mcp::qicut_global_skills::qicut_global_skill_read(&name)
                .map_err(anyhow::Error::msg)?
                .ok_or_else(|| anyhow::anyhow!("User-wide skill '{name}' was not found"))?;
            print!("{}", skill.content);
            return Ok(ExitCode::SUCCESS);
        }
        QiCutGlobalSkillsCliCommand::Install { name, file } => {
            let content = std::fs::read_to_string(&file).with_context(|| {
                format!("Could not read skill Markdown from {}", file.display())
            })?;
            qicut_mcp::qicut_global_skills::qicut_global_skill_install(&name, &content)
                .map_err(anyhow::Error::msg)?
        }
        QiCutGlobalSkillsCliCommand::Update {
            name,
            expected_sha256,
            file,
        } => {
            let content = std::fs::read_to_string(&file).with_context(|| {
                format!("Could not read skill Markdown from {}", file.display())
            })?;
            qicut_mcp::qicut_global_skills::qicut_global_skill_update(
                &name,
                &expected_sha256,
                &content,
            )
            .map_err(anyhow::Error::msg)?
        }
        QiCutGlobalSkillsCliCommand::Uninstall {
            name,
            expected_sha256,
        } => qicut_mcp::qicut_global_skills::qicut_global_skill_uninstall(&name, &expected_sha256)
            .map_err(anyhow::Error::msg)?,
        QiCutGlobalSkillsCliCommand::Catalog { command } => match command {
            QiCutGlobalSkillCatalogCliCommand::List { refresh } => {
                qicut_mcp::qicut_community_skills::qicut_community_skill_catalog(refresh)
                    .map_err(anyhow::Error::msg)?
            }
            QiCutGlobalSkillCatalogCliCommand::Read { name, repo, commit } => {
                qicut_mcp::qicut_community_skills::qicut_community_skill_read(&name, &repo, &commit)
                    .map_err(anyhow::Error::msg)?
            }
            QiCutGlobalSkillCatalogCliCommand::Install { name, repo, commit } => {
                qicut_mcp::qicut_global_skills::qicut_global_community_skill_install(
                    &name, &repo, &commit,
                )
                .map_err(anyhow::Error::msg)?
            }
            QiCutGlobalSkillCatalogCliCommand::Update {
                name,
                repo,
                commit,
                expected_sha256,
            } => qicut_mcp::qicut_global_skills::qicut_global_community_skill_update(
                &name,
                &repo,
                &commit,
                &expected_sha256,
            )
            .map_err(anyhow::Error::msg)?,
        },
    };
    println!("{}", serde_json::to_string_pretty(&value)?);
    Ok(ExitCode::SUCCESS)
}

fn qicut_service_cli(command: QiCutServiceCliCommand) -> anyhow::Result<ExitCode> {
    let store = QiCutServiceStore::for_current_user()?;
    match command {
        QiCutServiceCliCommand::List => {
            println!("{}", serde_json::to_string_pretty(&store.list()?)?);
        }
        QiCutServiceCliCommand::Add {
            name,
            url,
            auth_header,
            note,
            key_env,
        } => {
            let summary = store.put(QiCutServiceConfigInput {
                id: None,
                name,
                base_url: url,
                auth_header: Some(auth_header),
                note,
                key: qicut_cli_service_key(key_env.as_deref())?,
                clear_key: false,
            })?;
            println!("{}", serde_json::to_string_pretty(&summary)?);
        }
        QiCutServiceCliCommand::Update {
            id,
            name,
            url,
            auth_header,
            note,
            key_env,
            clear_key,
        } => {
            let summary = store.put(QiCutServiceConfigInput {
                id: Some(id),
                name,
                base_url: url,
                auth_header: Some(auth_header),
                note,
                key: qicut_cli_service_key(key_env.as_deref())?,
                clear_key,
            })?;
            println!("{}", serde_json::to_string_pretty(&summary)?);
        }
        QiCutServiceCliCommand::Remove { id } => {
            store.remove(&id)?;
            println!("{}", serde_json::to_string_pretty(&json!({"removed": id}))?);
        }
        QiCutServiceCliCommand::RemoveKey { id } => {
            let summary = store.remove_key(&id)?;
            println!("{}", serde_json::to_string_pretty(&summary)?);
        }
    }
    Ok(ExitCode::SUCCESS)
}

async fn qicut_mcp_cli(command: QiCutCliMcpCommand) -> anyhow::Result<ExitCode> {
    match command {
        QiCutCliMcpCommand::Tools { project } => {
            let (snapshot, mut client, server) = qicut_mcp_local_connect(&project).await?;
            let result =
                match tokio::time::timeout(
                    Duration::from_secs(30),
                    qicut_mcp_local_list_tools(&mut client),
                )
                .await
                {
                    Ok(Ok(tools)) => Ok(json!({
                        "product": "QiCut",
                        "project_id": snapshot.project_id,
                        "tools": tools
                    })),
                    Ok(Err(error)) => Err(error),
                    Err(error) => Err(anyhow::Error::new(error)
                        .context("listing local QiCut MCP tools timed out")),
                };
            let output = qicut_mcp_local_close(client, server, result).await?;
            qicut_mcp_local_check_size(&output)?;
            println!("{}", serde_json::to_string_pretty(&output)?);
            Ok(ExitCode::SUCCESS)
        }
        QiCutCliMcpCommand::Call {
            project,
            tool,
            arguments_json,
            arguments_file,
            yes,
        } => {
            let arguments = qicut_mcp_cli_arguments(arguments_json, arguments_file)?;
            let (snapshot, mut client, server) = qicut_mcp_local_connect(&project).await?;
            let result = match tokio::time::timeout(Duration::from_secs(120), async {
                let tools = qicut_mcp_local_list_tools(&mut client).await?;
                let descriptor = tools
                    .iter()
                    .find(|descriptor| {
                        descriptor.get("name").and_then(serde_json::Value::as_str)
                            == Some(&tool)
                    })
                    .ok_or_else(|| {
                        anyhow::anyhow!("QiCut MCP tool {tool:?} is not available")
                    })?;
                let read_only = descriptor
                    .get("annotations")
                    .and_then(|annotations| annotations.get("readOnlyHint"))
                    .and_then(serde_json::Value::as_bool)
                    == Some(true);
                anyhow::ensure!(
                    read_only || yes,
                    "QiCut MCP tool {tool:?} is not marked read-only; review its schema and rerun with --yes to authorize it"
                );
                if let Some(requested_project_id) = arguments.get("project_id") {
                    anyhow::ensure!(
                        requested_project_id.as_str() == Some(snapshot.project_id.as_str()),
                        "tool argument project_id must match the opened QiCut project ({})",
                        snapshot.project_id
                    );
                }
                let response = client
                    .call_tool_once(
                        rmcp::model::CallToolRequestParams::new(tool.clone())
                            .with_arguments(arguments),
                    )
                    .await
                    .context("local QiCut MCP tools/call failed")?;
                let value = match response {
                    rmcp::model::CallToolResponse::Complete(result) => {
                        qicut_cli_mcp_result(serde_json::to_value(result)?)?
                    }
                    rmcp::model::CallToolResponse::InputRequired(_) => {
                        anyhow::bail!("QiCut MCP tool requested interactive client input")
                    }
                    rmcp::model::CallToolResponse::Task(task) => serde_json::to_value(task)?,
                    _ => anyhow::bail!("QiCut MCP server returned an unsupported tool result"),
                };
                qicut_mcp_local_check_size(&value)?;
                Ok::<_, anyhow::Error>(json!({
                    "product": "QiCut",
                    "project_id": snapshot.project_id,
                    "tool": tool,
                    "result": value
                }))
            })
            .await
            {
                Ok(result) => result,
                Err(error) => Err(anyhow::Error::new(error).context("QiCut MCP tool call timed out")),
            };
            let output = qicut_mcp_local_close(client, server, result).await?;
            qicut_mcp_local_check_size(&output)?;
            println!("{}", serde_json::to_string_pretty(&output)?);
            Ok(ExitCode::SUCCESS)
        }
        QiCutCliMcpCommand::Stdio { command } => qicut_mcp_stdio_cli(command),
    }
}

fn qicut_export_subtitles_cli(
    project: &Path,
    sequence_id: &str,
    track_id: &str,
    output_name: &str,
) -> anyhow::Result<ExitCode> {
    anyhow::ensure!(
        output_name.len() <= 180
            && output_name.trim() == output_name
            && output_name.to_ascii_lowercase().ends_with(".vtt")
            && !output_name.chars().any(|c| c.is_control()
                || matches!(c, '/' | '\\' | ':' | '"' | '<' | '>' | '|' | '?' | '*'))
            && output_name.len() > 4,
        "output name must be a plain .vtt filename"
    );
    let store = QiCutProjectStore::open(qicut_manifest_path(project)?)?;
    let snapshot = store.snapshot()?;
    let track = snapshot
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .and_then(|sequence| sequence.tracks.iter().find(|track| track.id == track_id))
        .filter(|track| track.kind == QiCutTrackKind::Captions)
        .context("captions track was not found")?;
    let text = qicut_format_webvtt_document(&QiCutWebVttDocument {
        header: track.caption_header.clone(),
        notes: track.caption_notes.clone(),
        regions: track.caption_regions.clone(),
        styles: track.caption_styles.clone(),
        cues: track.captions.clone(),
    });
    let output = store.resolve_export_path(&format!("exports/{output_name}"))?;
    let parent = output.parent().context("export has no parent")?;
    std::fs::create_dir_all(parent)?;
    let mut temporary = tempfile::NamedTempFile::new_in(parent)?;
    temporary.write_all(text.as_bytes())?;
    temporary.as_file().sync_all()?;
    temporary.persist_noclobber(&output)?;
    println!(
        "{}",
        serde_json::to_string_pretty(
            &json!({"output_path": output, "cue_count": track.captions.len(), "language": track.caption_language, "label": track.caption_label})
        )?
    );
    Ok(ExitCode::SUCCESS)
}

async fn qicut_mcp_local_tool_call(
    client: &mut QiCutLocalMcpClient,
    tool: &str,
    arguments: serde_json::Value,
) -> anyhow::Result<serde_json::Value> {
    let arguments = arguments
        .as_object()
        .cloned()
        .context("tool arguments must be an object")?;
    let response = tokio::time::timeout(
        Duration::from_secs(600),
        client.call_tool_once(
            rmcp::model::CallToolRequestParams::new(tool.to_owned()).with_arguments(arguments),
        ),
    )
    .await
    .context("tool request timed out")??;
    let result = match response {
        rmcp::model::CallToolResponse::Complete(result) => {
            qicut_cli_mcp_result(serde_json::to_value(result)?)?
        }
        _ => anyhow::bail!("tool returned an unsupported response"),
    };
    qicut_mcp_local_check_size(&result)?;
    Ok(json!({"tool": tool, "result": result}))
}

/// MCP transport success can still carry a failed QiCut operation.
fn qicut_cli_mcp_result(result: serde_json::Value) -> anyhow::Result<serde_json::Value> {
    let payload = result.get("structuredContent").cloned().or_else(|| {
        result
            .get("content")
            .and_then(serde_json::Value::as_array)
            .into_iter()
            .flatten()
            .find_map(|block| {
                block
                    .get("text")
                    .and_then(serde_json::Value::as_str)
                    .and_then(|text| serde_json::from_str::<serde_json::Value>(text).ok())
            })
    });
    if let Some(payload) = payload
        && payload.get("ok").and_then(serde_json::Value::as_bool) == Some(false)
    {
        let error = &payload["error"];
        anyhow::bail!(
            "{}: {}",
            error["code"].as_str().unwrap_or("QICUT_ERROR"),
            error["message"].as_str().unwrap_or("operation failed")
        );
    }
    anyhow::ensure!(
        result.get("isError").and_then(serde_json::Value::as_bool) != Some(true),
        "MCP tool failed: {result}"
    );
    Ok(result)
}

async fn qicut_generate_cli(command: QiCutGenerateCommand) -> anyhow::Result<ExitCode> {
    let (project, tool, arguments, approved) = match command {
        QiCutGenerateCommand::Video {
            project,
            service_id,
            asset_id,
            operation_id,
            prompt,
            resolution,
            duration_seconds,
            aspect_ratio,
            first_frame_asset_id,
            last_frame_asset_id,
            reference_video_asset_id,
            reference_image_asset_ids,
            approve_cost,
        } => (
            project,
            "media.google_video_generate",
            json!({"service_id": service_id, "asset_id": asset_id, "operation_id": operation_id, "prompt": prompt, "resolution": resolution, "duration_seconds": duration_seconds, "aspect_ratio": aspect_ratio, "first_frame_asset_id": first_frame_asset_id, "last_frame_asset_id": last_frame_asset_id, "reference_video_asset_id": reference_video_asset_id, "reference_image_asset_ids": reference_image_asset_ids, "cost_approved_by_user": approve_cost}),
            approve_cost,
        ),
        QiCutGenerateCommand::Audio {
            project,
            kind,
            service_id,
            asset_id,
            operation_id,
            prompt,
            provider,
            model,
            duration_seconds,
            approve_cost,
        } => (
            project,
            "audio.generate",
            json!({"kind": kind, "service_id": service_id, "asset_id": asset_id, "operation_id": operation_id, "prompt": prompt, "provider": provider, "model": model, "duration_seconds": duration_seconds, "cost_approved_by_user": approve_cost}),
            approve_cost,
        ),
        QiCutGenerateCommand::Image {
            project,
            service_id,
            model,
            prompt,
            asset_id,
            ratio,
            size,
            format,
            transparent,
            approve_cost,
        } => (
            project,
            "image.generate",
            json!({"service_id": service_id, "model": model, "prompt": prompt, "asset_id": asset_id, "ratio": ratio, "size": size, "format": format, "transparent": transparent, "cost_approved_by_user": approve_cost}),
            approve_cost,
        ),
        QiCutGenerateCommand::Speech {
            project,
            service_id,
            voice,
            text,
            provider,
            model,
            asset_id,
            format,
            approve_cost,
        } => (
            project,
            "audio.synthesize",
            json!({"service_id": service_id, "voice": voice, "text": text, "provider": provider, "model": model, "asset_id": asset_id, "format": format, "cost_approved_by_user": approve_cost}),
            approve_cost,
        ),
    };
    anyhow::ensure!(
        approved,
        "generation requires --approve-cost for the specified request"
    );
    qicut_mcp_cli_direct(&project, tool, arguments).await
}

async fn qicut_web_cli(command: QiCutWebCommand) -> anyhow::Result<ExitCode> {
    let (project, tool, arguments) = match command {
        QiCutWebCommand::Search {
            project,
            provider,
            service_id,
            queries,
            approve_cost,
        } => {
            anyhow::ensure!(approve_cost, "external search requires --approve-cost");
            let tool = match provider {
                QiCutWebProvider::Brave => "media.brave_web_search",
                QiCutWebProvider::Keenable => "media.keenable_web_search",
                QiCutWebProvider::Tavily => "media.tavily_web_search",
            };
            (
                project,
                tool,
                json!({"service_id": service_id, "query": queries}),
            )
        }
        QiCutWebCommand::Fetch { project, urls } => {
            (project, "media.web_fetch", json!({"url": urls}))
        }
    };
    qicut_mcp_cli_direct(&project, tool, arguments).await
}

async fn qicut_image_jobs_cli(command: QiCutImageJobsCommand) -> anyhow::Result<ExitCode> {
    let (project, tool, arguments) = match command {
        QiCutImageJobsCommand::Submit {
            project,
            service_id,
            model,
            prompt,
            aspect_ratio,
            size,
            operation_id,
            approve_cost,
        } => {
            anyhow::ensure!(approve_cost, "image submission requires --approve-cost");
            (
                project,
                "media.fal_image_submit",
                json!({"service_id": service_id, "model": model, "prompt": prompt, "aspect_ratio": aspect_ratio, "size": size, "operation_id": operation_id, "cost_approved_by_user": true}),
            )
        }
        QiCutImageJobsCommand::List { project } => (project, "media.fal_image_jobs", json!({})),
        QiCutImageJobsCommand::Status {
            project,
            operation_id,
        } => (
            project,
            "media.fal_image_status",
            json!({"operation_id": operation_id}),
        ),
        QiCutImageJobsCommand::Take {
            project,
            operation_id,
            asset_id,
            import_operation_id,
        } => (
            project,
            "media.fal_image_take",
            json!({"operation_id": operation_id, "asset_id": asset_id, "import_operation_id": import_operation_id.unwrap_or_else(qicut_new_operation_id)}),
        ),
    };
    qicut_mcp_cli_direct(&project, tool, arguments).await
}

async fn qicut_video_jobs_cli(command: QiCutVideoJobsCommand) -> anyhow::Result<ExitCode> {
    if let QiCutVideoJobsCommand::Submit {
        project,
        provider,
        service_id,
        model,
        prompt,
        duration_seconds,
        resolution,
        aspect_ratio,
        first_frame_asset_id,
        last_frame_asset_id,
        reference_image_asset_ids,
        reference_video_asset_ids,
        reference_audio_asset_ids,
        operation_id,
        approve_cost,
    } = command
    {
        anyhow::ensure!(approve_cost, "video submission requires --approve-cost");
        let tool = match provider {
            QiCutVideoJobProvider::Fal => "media.fal_video_submit",
            QiCutVideoJobProvider::Volcengine => "media.volcengine_video_submit",
            QiCutVideoJobProvider::Openrouter => "media.openrouter_video_submit",
        };
        if matches!(provider, QiCutVideoJobProvider::Openrouter) {
            anyhow::ensure!(resolution.is_some(), "OpenRouter requires --resolution");
            anyhow::ensure!(
                operation_id.is_none(),
                "OpenRouter assigns a provider task ID and does not accept --operation-id"
            );
        }
        if matches!(provider, QiCutVideoJobProvider::Fal) {
            anyhow::ensure!(
                resolution.is_none(),
                "Fal model resolution is selected by the provider"
            );
        }
        anyhow::ensure!(
            matches!(provider, QiCutVideoJobProvider::Openrouter)
                || (reference_video_asset_ids.is_empty() && reference_audio_asset_ids.is_empty()),
            "these reference options require OpenRouter"
        );
        let mut args = json!({"service_id": service_id, "model": model, "prompt": prompt, "duration_seconds": duration_seconds, "resolution": resolution, "aspect_ratio": aspect_ratio, "first_frame_asset_id": first_frame_asset_id, "last_frame_asset_id": last_frame_asset_id, "reference_image_asset_ids": reference_image_asset_ids, "cost_approved_by_user": true});
        if matches!(provider, QiCutVideoJobProvider::Openrouter) {
            args["reference_video_asset_id"] = json!(reference_video_asset_ids.first());
            args["additional_reference_video_asset_ids"] =
                json!(reference_video_asset_ids.iter().skip(1).collect::<Vec<_>>());
            args["reference_audio_asset_ids"] = json!(reference_audio_asset_ids);
        }
        if !matches!(provider, QiCutVideoJobProvider::Openrouter) {
            args["operation_id"] = json!(operation_id.unwrap_or_else(qicut_new_operation_id));
        }
        return qicut_mcp_cli_direct(&project, tool, args).await;
    }
    let (project, provider, action, job_id, asset_id, operation_id) = match command {
        QiCutVideoJobsCommand::Submit { .. } => unreachable!(),
        QiCutVideoJobsCommand::List { project, provider } => {
            (project, provider, "jobs", None, None, None)
        }
        QiCutVideoJobsCommand::Status {
            project,
            provider,
            job_id,
        } => (project, provider, "status", Some(job_id), None, None),
        QiCutVideoJobsCommand::Take {
            project,
            provider,
            job_id,
            asset_id,
            operation_id,
        } => (
            project,
            provider,
            "take",
            Some(job_id),
            Some(asset_id),
            operation_id,
        ),
    };
    let tool = match (provider, action) {
        (QiCutVideoJobProvider::Fal, "jobs") => "media.fal_video_jobs",
        (QiCutVideoJobProvider::Fal, "status") => "media.fal_video_status",
        (QiCutVideoJobProvider::Fal, _) => "media.fal_video_take",
        (QiCutVideoJobProvider::Volcengine, "jobs") => "media.volcengine_video_jobs",
        (QiCutVideoJobProvider::Volcengine, "status") => "media.volcengine_video_status",
        (QiCutVideoJobProvider::Volcengine, _) => "media.volcengine_video_take",
        (QiCutVideoJobProvider::Openrouter, "jobs") => "media.openrouter_video_jobs",
        (QiCutVideoJobProvider::Openrouter, "status") => "media.openrouter_video_status",
        (QiCutVideoJobProvider::Openrouter, _) => "media.openrouter_video_take",
    };
    let mut arguments = json!({});
    if let Some(id) = job_id {
        let key = if matches!(provider, QiCutVideoJobProvider::Openrouter) {
            "task_id"
        } else {
            "operation_id"
        };
        arguments[key] = json!(id);
    }
    if let Some(asset_id) = asset_id {
        arguments["asset_id"] = json!(asset_id);
        if matches!(provider, QiCutVideoJobProvider::Openrouter) {
            arguments["operation_id"] = json!(operation_id.unwrap_or_else(qicut_new_operation_id));
        } else {
            arguments["import_operation_id"] =
                json!(operation_id.unwrap_or_else(qicut_new_operation_id));
        }
    }
    qicut_mcp_cli_direct(&project, tool, arguments).await
}

async fn qicut_mcp_cli_direct(
    project: &Path,
    tool: &str,
    mut arguments: serde_json::Value,
) -> anyhow::Result<ExitCode> {
    let (snapshot, mut client, server) = qicut_mcp_local_connect(project).await?;
    arguments["project_id"] = json!(snapshot.project_id);
    if matches!(
        tool,
        "audio.generate"
            | "media.google_video_generate"
            | "nle.import_xmeml"
            | "nle.import_edl"
            | "nle.import_edl_bundle"
            | "caption.import_subtitles"
            | "media.fal_video_take"
            | "media.volcengine_video_take"
            | "media.openrouter_video_take"
            | "media.fal_video_submit"
            | "media.volcengine_video_submit"
            | "media.fal_image_take"
    ) {
        arguments["expected_revision"] = json!(snapshot.revision);
    }
    let result = qicut_mcp_local_tool_call(&mut client, tool, arguments).await;
    let output = qicut_mcp_local_close(client, server, result).await?;
    println!("{}", serde_json::to_string_pretty(&output)?);
    Ok(ExitCode::SUCCESS)
}

type QiCutLocalMcpClient = rmcp::service::RunningService<rmcp::RoleClient, ()>;
type QiCutLocalMcpServer =
    rmcp::service::RunningService<rmcp::RoleServer, qicut_mcp::QiCutMcpServer>;

async fn qicut_mcp_local_connect(
    project_path: &Path,
) -> anyhow::Result<(QiCutProject, QiCutLocalMcpClient, QiCutLocalMcpServer)> {
    let manifest = if project_path.is_dir() {
        project_path.join(qicut_core::QICUT_MANIFEST_NAME)
    } else {
        project_path.to_path_buf()
    };
    let manifest = std::fs::canonicalize(&manifest)
        .with_context(|| format!("cannot resolve QiCut project {}", manifest.display()))?;
    let store = QiCutProjectStore::open(&manifest)
        .with_context(|| format!("cannot open QiCut project {}", manifest.display()))?;
    let snapshot = store.snapshot()?;
    let server = qicut_mcp::QiCutMcpServer::new(store, &snapshot).map_err(anyhow::Error::msg)?;

    let (client_io, server_io) = tokio::io::duplex(256 * 1024);
    let (client_read, client_write) = tokio::io::split(client_io);
    let (server_read, server_write) = tokio::io::split(server_io);
    let server_transport =
        rmcp::transport::async_rw::AsyncRwTransport::new(server_read, server_write);
    let client_transport =
        rmcp::transport::async_rw::AsyncRwTransport::new(client_read, client_write);
    let (server, client) = match tokio::time::timeout(Duration::from_secs(15), async {
        tokio::try_join!(
            async {
                server
                    .serve(server_transport)
                    .await
                    .map_err(anyhow::Error::from)
            },
            async { ().serve(client_transport).await.map_err(anyhow::Error::from) }
        )
    })
    .await
    {
        Ok(Ok(services)) => services,
        Ok(Err(error)) => {
            return Err(error.context("local QiCut MCP initialization failed"));
        }
        Err(error) => {
            return Err(
                anyhow::Error::new(error).context("local QiCut MCP initialization timed out")
            );
        }
    };
    Ok((snapshot, client, server))
}

async fn qicut_mcp_local_list_tools(
    client: &mut QiCutLocalMcpClient,
) -> anyhow::Result<Vec<serde_json::Value>> {
    let mut tools = Vec::new();
    let mut cursor = None;
    let mut seen_cursors = BTreeSet::new();
    loop {
        let params = cursor
            .clone()
            .map(|cursor| rmcp::model::PaginatedRequestParams::default().with_cursor(Some(cursor)));
        let page = client
            .list_tools(params)
            .await
            .context("local QiCut MCP tools/list failed")?;
        for tool in page.tools {
            tools.push(serde_json::to_value(tool)?);
            anyhow::ensure!(
                tools.len() <= 4096,
                "QiCut MCP server returned more than 4096 tools"
            );
        }
        let Some(next_cursor) = page.next_cursor else {
            break;
        };
        anyhow::ensure!(
            !next_cursor.is_empty()
                && next_cursor.len() <= 1024
                && seen_cursors.insert(next_cursor.clone()),
            "QiCut MCP server returned an invalid or repeated pagination cursor"
        );
        cursor = Some(next_cursor);
    }
    qicut_mcp_local_check_size(&tools)?;
    Ok(tools)
}

fn qicut_mcp_cli_arguments(
    arguments_json: Option<String>,
    arguments_file: Option<PathBuf>,
) -> anyhow::Result<serde_json::Map<String, serde_json::Value>> {
    const ARGUMENT_LIMIT: usize = 2 * 1024 * 1024;
    let bytes = match (arguments_json, arguments_file) {
        (Some(value), None) => {
            anyhow::ensure!(
                value.len() <= ARGUMENT_LIMIT,
                "MCP tool arguments exceed QiCut's 2 MiB limit"
            );
            value.into_bytes()
        }
        (None, Some(path)) => {
            let metadata = std::fs::metadata(&path)
                .with_context(|| format!("cannot inspect MCP arguments file {}", path.display()))?;
            anyhow::ensure!(
                metadata.len() <= ARGUMENT_LIMIT as u64,
                "MCP tool arguments exceed QiCut's 2 MiB limit"
            );
            let bytes = std::fs::read(&path)
                .with_context(|| format!("cannot read MCP arguments file {}", path.display()))?;
            anyhow::ensure!(
                bytes.len() <= ARGUMENT_LIMIT,
                "MCP tool arguments exceed QiCut's 2 MiB limit"
            );
            bytes
        }
        (None, None) => b"{}".to_vec(),
        (Some(_), Some(_)) => {
            anyhow::bail!("provide either --arguments-json or --arguments-file, not both")
        }
    };
    let arguments: serde_json::Value =
        serde_json::from_slice(&bytes).context("MCP tool arguments must be valid JSON")?;
    let serde_json::Value::Object(arguments) = arguments else {
        anyhow::bail!("MCP tool arguments must be a JSON object");
    };
    Ok(arguments)
}

fn qicut_mcp_local_check_size(value: &impl Serialize) -> anyhow::Result<()> {
    const RESPONSE_LIMIT: usize = 8 * 1024 * 1024;
    let encoded = serde_json::to_vec(value)?;
    anyhow::ensure!(
        encoded.len() <= RESPONSE_LIMIT,
        "local QiCut MCP payload exceeds QiCut's 8 MiB response limit"
    );
    Ok(())
}

async fn qicut_mcp_local_close<T>(
    mut client: QiCutLocalMcpClient,
    mut server: QiCutLocalMcpServer,
    result: anyhow::Result<T>,
) -> anyhow::Result<T> {
    let client_close = client
        .close_with_timeout(Duration::from_secs(3))
        .await
        .map_err(anyhow::Error::from);
    let server_close = server
        .close_with_timeout(Duration::from_secs(3))
        .await
        .map_err(anyhow::Error::from);
    match result {
        Err(error) => Err(error),
        Ok(value) => {
            let client_close =
                client_close.context("local QiCut MCP client did not close cleanly")?;
            let server_close =
                server_close.context("local QiCut MCP server did not close cleanly")?;
            anyhow::ensure!(
                client_close.is_some() && server_close.is_some(),
                "local QiCut MCP connection shutdown timed out"
            );
            Ok(value)
        }
    }
}

fn qicut_mcp_stdio_cli(command: QiCutCliMcpStdioCommand) -> anyhow::Result<ExitCode> {
    let store = QiCutMcpStdioStore::for_current_user()?;
    match command {
        QiCutCliMcpStdioCommand::List => {
            println!("{}", serde_json::to_string_pretty(&store.summaries()?)?);
        }
        QiCutCliMcpStdioCommand::Add {
            id,
            name,
            command,
            args,
            environment,
        } => {
            let summary = store.put(QiCutMcpStdioServerInput {
                id,
                name,
                command,
                args,
                environment,
            })?;
            println!("{}", serde_json::to_string_pretty(&summary)?);
        }
        QiCutCliMcpStdioCommand::Remove { id } => {
            store.remove(&id)?;
            println!("{}", serde_json::to_string_pretty(&json!({"removed": id}))?);
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn qicut_cli_service_key(key_env_name: Option<&str>) -> anyhow::Result<Option<Zeroizing<String>>> {
    key_env_name
        .map(|name| {
            anyhow::ensure!(
                !name.is_empty()
                    && name
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_'),
                "--key-env must name an environment variable"
            );
            let value = env::var(name).map_err(|_| {
                anyhow::anyhow!("service key environment variable {name} is not set")
            })?;
            Ok(Zeroizing::new(value))
        })
        .transpose()
}

fn qicut_open(project: &Path) -> anyhow::Result<ExitCode> {
    let manifest = if project.is_dir() {
        project.join(qicut_core::QICUT_MANIFEST_NAME)
    } else {
        project.to_path_buf()
    };
    let manifest = std::fs::canonicalize(manifest)?;
    let snapshot = {
        let store = QiCutProjectStore::open(&manifest)?;
        store.snapshot()?
    };

    #[cfg(windows)]
    {
        let desktop_program = qicut_desktop_program()?;
        let child = Command::new(&desktop_program).arg(&manifest).spawn()?;
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "product": "QiCut",
                "opened": true,
                "project_id": snapshot.project_id,
                "project": manifest,
                "desktop_program": desktop_program,
                "desktop_process_id": child.id(),
                "browser_runtime": false
            }))?
        );
        Ok(ExitCode::SUCCESS)
    }

    #[cfg(not(windows))]
    {
        let _ = snapshot;
        anyhow::bail!("the QiCut native desktop editor currently targets Windows")
    }
}

#[cfg(windows)]
fn qicut_desktop_program() -> anyhow::Result<PathBuf> {
    if let Some(configured) = env::var_os("QICUT_DESKTOP") {
        let configured = PathBuf::from(configured);
        anyhow::ensure!(
            configured.is_file(),
            "QICUT_DESKTOP does not point to a desktop executable: {}",
            configured.display()
        );
        return Ok(configured);
    }
    let current_executable = env::current_exe()?;
    let sibling = current_executable
        .parent()
        .ok_or_else(|| anyhow::anyhow!("qicut executable has no parent directory"))?
        .join("qicut-desktop.exe");
    anyhow::ensure!(
        sibling.is_file(),
        "native desktop executable was not found at {}; set QICUT_DESKTOP to its path",
        sibling.display()
    );
    Ok(sibling)
}

async fn qicut_import_openfilm(
    film: &Path,
    project: Option<&Path>,
    requested_project_id: Option<&str>,
    requested_name: Option<&str>,
) -> anyhow::Result<ExitCode> {
    let film_path = std::fs::canonicalize(film)?;
    let source_directory = film_path
        .parent()
        .ok_or_else(|| anyhow::anyhow!("film.html has no parent directory"))?;
    let manifest = project.map_or_else(
        || source_directory.join("QiCut.project.json"),
        Path::to_path_buf,
    );
    let manifest_directory = manifest
        .parent()
        .filter(|directory| !directory.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let canonical_manifest_directory = std::fs::canonicalize(manifest_directory)?;
    if canonical_manifest_directory != source_directory {
        anyhow::bail!(
            "the QiCut project manifest must be beside film.html so media paths stay portable"
        );
    }
    let manifest_filename = manifest
        .file_name()
        .ok_or_else(|| anyhow::anyhow!("project manifest needs a filename"))?;
    let manifest = canonical_manifest_directory.join(manifest_filename);
    let default_name = source_directory
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("OpenFilm Import");
    let name = requested_name.unwrap_or(default_name);
    let project_id =
        requested_project_id.map_or_else(|| qicut_safe_project_id(name), str::to_owned);
    let imported = QiCutOpenFilmImporter::from_environment()
        .import_file(&film_path, project_id, name)
        .await?;
    let created_lut_files = imported.created_lut_files.clone();
    let created_font_files = imported.created_font_files.clone();
    let _store = match QiCutProjectStore::create(&manifest, imported.project.clone()) {
        Ok(store) => store,
        Err(error) => {
            for path in created_lut_files.into_iter().chain(created_font_files) {
                let _ = std::fs::remove_file(path);
            }
            return Err(error.into());
        }
    };
    println!(
        "{}",
        serde_json::to_string_pretty(&json!({
            "product": "QiCut",
            "manifest": manifest,
            "project": imported.project,
            "migration": {
                "imported_clip_count": imported.imported_clip_count,
                "skipped_element_count": imported.skipped_element_count,
                "diagnostics": imported.diagnostics
            }
        }))?
    );
    Ok(ExitCode::SUCCESS)
}

fn qicut_safe_project_id(name: &str) -> String {
    let normalized = name
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || matches!(character, '_' | '-') {
                character
            } else {
                '_'
            }
        })
        .take(48)
        .collect::<String>();
    if normalized.is_empty() {
        "project_openfilm_import".to_owned()
    } else {
        format!("project_{normalized}")
    }
}

async fn qicut_preview(
    manifest: &Path,
    sequence_id: &str,
    time_us: u64,
    output_name: &str,
    overwrite: bool,
) -> anyhow::Result<ExitCode> {
    let store = QiCutProjectStore::open(manifest)?;
    let project = store.snapshot()?;
    let engine = QiCutRenderEngine::from_environment();
    let output_path = format!("exports/{output_name}");
    let result = engine
        .render_frame(
            &store,
            &project,
            sequence_id,
            time_us,
            &output_path,
            overwrite,
        )
        .await?;
    println!("{}", serde_json::to_string_pretty(&result)?);
    Ok(ExitCode::SUCCESS)
}

async fn qicut_audio_loudness(
    manifest: &Path,
    sequence_id: &str,
    from_us: Option<u64>,
    to_us: Option<u64>,
) -> anyhow::Result<ExitCode> {
    anyhow::ensure!(
        from_us.is_some() == to_us.is_some(),
        "--from-us and --to-us must be provided together"
    );
    if let (Some(from_us), Some(to_us)) = (from_us, to_us) {
        anyhow::ensure!(from_us < to_us, "--from-us must be less than --to-us");
    }
    let store = QiCutProjectStore::open(manifest)?;
    let project = store.snapshot()?;
    let engine = QiCutRenderEngine::from_environment();
    let result = engine
        .analyze_sequence_loudness(&store, &project, sequence_id, from_us, to_us)
        .await?;
    println!("{}", serde_json::to_string_pretty(&result)?);
    Ok(ExitCode::SUCCESS)
}

async fn qicut_look(request: QiCutLookRequest<'_>) -> anyhow::Result<ExitCode> {
    anyhow::ensure!(
        (1..=200).contains(&request.count),
        "--count must be between 1 and 200"
    );
    anyhow::ensure!(
        request.from_us.is_some() == request.to_us.is_some(),
        "--from-us and --to-us must be provided together"
    );
    let store = QiCutProjectStore::open(request.manifest)?;
    let project = store.snapshot()?;
    let sequence = request
        .sequence_id
        .and_then(|sequence_id| {
            project
                .sequences
                .iter()
                .find(|sequence| sequence.id == sequence_id)
        })
        .or_else(|| {
            request
                .sequence_id
                .is_none()
                .then(|| project.sequences.first())
                .flatten()
        })
        .ok_or_else(|| {
            anyhow::anyhow!(
                "the requested sequence was not found; choose a sequence_id from qicut inspect"
            )
        })?;
    let duration_us = qicut_sequence_duration_us(sequence);
    anyhow::ensure!(
        duration_us > 0,
        "the selected sequence has no renderable duration"
    );
    let sample_times = qicut_look_sample_times(
        duration_us,
        request.requested_times_us,
        request.from_us,
        request.to_us,
        request.count,
    )?;
    let output_path = store.resolve_export_path(request.output_name)?;
    anyhow::ensure!(
        request.overwrite || !output_path.exists(),
        "output already exists; pass --overwrite to replace it: {}",
        output_path.display()
    );
    let job_stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let mut temporary_frames = Vec::with_capacity(sample_times.len());
    let render_result: anyhow::Result<RgbaImage> = async {
        let columns = 3_u32.min(sample_times.len() as u32).max(1);
        let rows = (sample_times.len() as u32).div_ceil(columns);
        let tile_width = 320_u32;
        let image_height = 180_u32;
        let label_height = 24_u32;
        let mut contact_sheet = RgbaImage::from_pixel(
            columns * tile_width,
            rows * (image_height + label_height),
            Rgba([19, 21, 26, 255]),
        );
        let engine = QiCutRenderEngine::from_environment();
        for (index, time_us) in sample_times.iter().enumerate() {
            let frame_name = format!(".QiCut-look-{job_stamp}-{index:03}.png");
            let frame_path = store.resolve_export_path(&frame_name)?;
            temporary_frames.push(frame_path.clone());
            engine
                .render_frame(
                    &store,
                    &project,
                    &sequence.id,
                    *time_us,
                    &format!("exports/{frame_name}"),
                    true,
                )
                .await?;
            let frame = image::open(&frame_path)?.to_rgba8();
            let tile =
                image::imageops::resize(&frame, tile_width, image_height, FilterType::Lanczos3);
            let column = index as u32 % columns;
            let row = index as u32 / columns;
            let x = column * tile_width;
            let y = row * (image_height + label_height);
            image::imageops::overlay(&mut contact_sheet, &tile, i64::from(x), i64::from(y));
            qicut_draw_time_label(
                &mut contact_sheet,
                x + 8,
                y + image_height + 8,
                &qicut_format_time_us(*time_us),
            );
        }
        Ok(contact_sheet)
    }
    .await;
    for frame_path in temporary_frames {
        let _ = std::fs::remove_file(frame_path);
    }
    let contact_sheet = render_result?;
    let output_width = contact_sheet.width();
    let output_height = contact_sheet.height();
    let output_parent = output_path
        .parent()
        .ok_or_else(|| anyhow::anyhow!("resolved output path has no parent directory"))?;
    let mut temporary = tempfile::Builder::new()
        .prefix(".QiCut-look-output-")
        .suffix(".png")
        .tempfile_in(output_parent)?;
    DynamicImage::ImageRgba8(contact_sheet).write_to(&mut temporary, ImageFormat::Png)?;
    temporary.as_file().sync_all()?;
    if request.overwrite {
        temporary.persist(&output_path)?;
    } else {
        temporary.persist_noclobber(&output_path)?;
    }
    println!(
        "{}",
        serde_json::to_string_pretty(&json!({
            "product": "QiCut",
            "project_revision": project.revision,
            "sequence_id": sequence.id,
            "sequence_duration_us": duration_us,
            "sample_times_us": sample_times,
            "output": output_path,
            "width": output_width,
            "height": output_height,
            "frames": sample_times.len()
        }))?
    );
    Ok(ExitCode::SUCCESS)
}

fn qicut_sequence_duration_us(sequence: &QiCutSequence) -> u64 {
    sequence
        .tracks
        .iter()
        .flat_map(|track| {
            let clip_ends = track.clips.iter().filter_map(|clip| {
                clip.timeline_duration_us()
                    .map(|duration| clip.start_us.saturating_add(duration))
            });
            let caption_ends = track.captions.iter().map(|caption| caption.end_us);
            clip_ends.chain(caption_ends)
        })
        .max()
        .unwrap_or(0)
}

fn qicut_look_sample_times(
    duration_us: u64,
    requested_times_us: &[u64],
    from_us: Option<u64>,
    to_us: Option<u64>,
    count: usize,
) -> anyhow::Result<Vec<u64>> {
    let mut sample_times = requested_times_us.to_vec();
    if let (Some(from_us), Some(to_us)) = (from_us, to_us) {
        anyhow::ensure!(from_us < to_us, "--from-us must be less than --to-us");
        anyhow::ensure!(
            to_us <= duration_us,
            "--to-us exceeds the sequence duration"
        );
        let range_duration = to_us - from_us;
        sample_times.extend((0..count).map(|index| {
            from_us.saturating_add(
                ((u128::from(range_duration) * (2 * index as u128 + 1)) / (2 * count as u128))
                    as u64,
            )
        }));
    }
    if sample_times.is_empty() {
        sample_times.extend((0..count).map(|index| {
            ((u128::from(duration_us) * (2 * index as u128 + 1)) / (2 * count as u128)) as u64
        }));
    }
    anyhow::ensure!(
        sample_times.iter().all(|time_us| *time_us < duration_us),
        "a --time-us value must be before the sequence end"
    );
    sample_times.sort_unstable();
    sample_times.dedup();
    anyhow::ensure!(
        !sample_times.is_empty(),
        "at least one look sample is required"
    );
    Ok(sample_times)
}

fn qicut_format_time_us(time_us: u64) -> String {
    let milliseconds = time_us / 1_000;
    let hours = milliseconds / 3_600_000;
    let minutes = (milliseconds / 60_000) % 60;
    let seconds = (milliseconds / 1_000) % 60;
    let millis = milliseconds % 1_000;
    format!("{hours:02}:{minutes:02}:{seconds:02}.{millis:03}")
}

fn qicut_draw_time_label(image: &mut RgbaImage, x: u32, y: u32, label: &str) {
    const GLYPHS: [[&str; 5]; 12] = [
        ["111", "101", "101", "101", "111"],
        ["010", "110", "010", "010", "111"],
        ["111", "001", "111", "100", "111"],
        ["111", "001", "111", "001", "111"],
        ["101", "101", "111", "001", "001"],
        ["111", "100", "111", "001", "111"],
        ["111", "100", "111", "101", "111"],
        ["111", "001", "010", "010", "010"],
        ["111", "101", "111", "101", "111"],
        ["111", "101", "111", "001", "111"],
        ["000", "010", "000", "010", "000"],
        ["000", "000", "000", "000", "010"],
    ];
    for (character_index, character) in label.chars().enumerate() {
        let glyph_index = match character {
            '0'..='9' => character as usize - '0' as usize,
            ':' => 10,
            '.' => 11,
            _ => continue,
        };
        let glyph_x = x + character_index as u32 * 5;
        for (row, pattern) in GLYPHS[glyph_index].iter().enumerate() {
            for (column, pixel) in pattern.bytes().enumerate() {
                if pixel == b'1' {
                    let target_x = glyph_x + column as u32;
                    let target_y = y + row as u32;
                    if target_x < image.width() && target_y < image.height() {
                        image.put_pixel(target_x, target_y, Rgba([235, 238, 245, 255]));
                    }
                }
            }
        }
    }
}

async fn qicut_render(request: QiCutCliRenderRequest<'_>) -> anyhow::Result<ExitCode> {
    anyhow::ensure!(
        request
            .options
            .samples
            .is_none_or(|samples| (1..=64).contains(&samples)),
        "--samples must be between 1 and 64"
    );
    anyhow::ensure!(
        request
            .options
            .shutter
            .is_none_or(|shutter| { shutter.is_finite() && (0.0..=1.0).contains(&shutter) }),
        "--shutter must be between 0 and 1"
    );
    let QiCutCliRenderRequest {
        manifest,
        sequence_id,
        output_name,
        overwrite,
        options,
    } = request;
    let store = QiCutProjectStore::open(manifest)?;
    let project = store.snapshot()?;
    let engine = QiCutRenderEngine::from_environment();
    let default_output_name = format!(
        "QiCut-export.{}",
        options.video_codec.output_extension(options.alpha)
    );
    let output_name = output_name.unwrap_or(&default_output_name);
    let output_path = format!("exports/{output_name}");
    let result = engine
        .export_sequence_with_options(
            &store,
            &project,
            sequence_id,
            &output_path,
            overwrite,
            options,
        )
        .await?;
    println!("{}", serde_json::to_string_pretty(&result)?);
    Ok(ExitCode::SUCCESS)
}

async fn qicut_export_still(
    manifest: &Path,
    sequence_id: &str,
    output_name: Option<&str>,
    options: QiCutStillExportOptions,
    overwrite: bool,
) -> anyhow::Result<ExitCode> {
    anyhow::ensure!(
        options
            .short_edge
            .is_none_or(|edge| edge.is_finite() && (64.0..=4096.0).contains(&edge)),
        "--short-edge must be between 64 and 4096 pixels"
    );
    let store = QiCutProjectStore::open(manifest)?;
    let project = store.snapshot()?;
    let engine = QiCutRenderEngine::from_environment();
    let output_name = output_name.unwrap_or("QiCut-poster.png");
    let output_path = format!("exports/{output_name}");
    let result = engine
        .export_sequence_still(
            &store,
            &project,
            sequence_id,
            &output_path,
            overwrite,
            options,
        )
        .await?;
    println!("{}", serde_json::to_string_pretty(&result)?);
    Ok(ExitCode::SUCCESS)
}

async fn qicut_export_stills(
    manifest: &Path,
    sequence_id: &str,
    output_name: &str,
    options: QiCutStillBatchExportOptions,
) -> anyhow::Result<ExitCode> {
    anyhow::ensure!(
        options
            .short_edge
            .is_none_or(|edge| edge.is_finite() && (64.0..=4096.0).contains(&edge)),
        "--short-edge must be between 64 and 4096 pixels"
    );
    anyhow::ensure!(
        options.at_us.len() <= 500,
        "--at-us accepts at most 500 moments"
    );
    let store = QiCutProjectStore::open(manifest)?;
    let project = store.snapshot()?;
    let engine = QiCutRenderEngine::from_environment();
    let result = engine
        .export_sequence_stills(&store, &project, sequence_id, output_name, options)
        .await?;
    println!("{}", serde_json::to_string_pretty(&result)?);
    Ok(ExitCode::SUCCESS)
}

async fn qicut_export_gif(
    manifest: &Path,
    sequence_id: &str,
    output_name: Option<&str>,
    options: QiCutGifExportOptions,
    overwrite: bool,
) -> anyhow::Result<ExitCode> {
    anyhow::ensure!(
        (options.from_us.is_some() == options.to_us.is_some())
            && options
                .from_us
                .zip(options.to_us)
                .is_none_or(|(from, to)| from < to),
        "--from-us and --to-us must be supplied together with from-us less than to-us"
    );
    anyhow::ensure!(
        options
            .width
            .is_none_or(|value| value.is_finite() && (64.0..=1920.0).contains(&value)),
        "--width must be between 64 and 1920 pixels"
    );
    anyhow::ensure!(
        options
            .fps
            .is_none_or(|value| value.is_finite() && (1.0..=50.0).contains(&value)),
        "--fps must be between 1 and 50"
    );
    let store = QiCutProjectStore::open(manifest)?;
    let project = store.snapshot()?;
    let engine = QiCutRenderEngine::from_environment();
    let output_name = output_name.unwrap_or("QiCut-export.gif");
    let output_path = format!("exports/{output_name}");
    let result = engine
        .export_sequence_gif(
            &store,
            &project,
            sequence_id,
            &output_path,
            overwrite,
            options,
        )
        .await?;
    println!("{}", serde_json::to_string_pretty(&result)?);
    Ok(ExitCode::SUCCESS)
}

async fn qicut_export_audio(
    manifest: &Path,
    sequence_id: &str,
    output_name: Option<&str>,
    from_us: Option<u64>,
    to_us: Option<u64>,
    loudness_lufs: Option<f64>,
    overwrite: bool,
) -> anyhow::Result<ExitCode> {
    anyhow::ensure!(
        (from_us.is_some() == to_us.is_some())
            && from_us.zip(to_us).is_none_or(|(from, to)| from < to),
        "--from-us and --to-us must be supplied together with from-us less than to-us"
    );
    anyhow::ensure!(
        loudness_lufs.is_none_or(|target| target.is_finite() && (-70.0..=-5.0).contains(&target)),
        "--loudness-lufs must be between -70 and -5"
    );
    let store = QiCutProjectStore::open(manifest)?;
    let project = store.snapshot()?;
    let engine = QiCutRenderEngine::from_environment();
    let output_name = output_name.unwrap_or("QiCut-audio-mix.wav");
    let output_path = format!("exports/{output_name}");
    let result = engine
        .export_sequence_audio(
            &store,
            &project,
            sequence_id,
            &output_path,
            overwrite,
            QiCutAudioExportOptions {
                from_us,
                to_us,
                loudness_lufs,
            },
        )
        .await?;
    println!("{}", serde_json::to_string_pretty(&result)?);
    Ok(ExitCode::SUCCESS)
}

async fn qicut_export_audio_stems(
    manifest: &Path,
    sequence_id: &str,
    output_base_name: Option<&str>,
    from_us: Option<u64>,
    to_us: Option<u64>,
    per_track: bool,
) -> anyhow::Result<ExitCode> {
    anyhow::ensure!(
        (from_us.is_some() == to_us.is_some())
            && from_us.zip(to_us).is_none_or(|(from, to)| from < to),
        "--from-us and --to-us must be supplied together with from-us less than to-us"
    );
    let store = QiCutProjectStore::open(manifest)?;
    let project = store.snapshot()?;
    let engine = QiCutRenderEngine::from_environment();
    let output_base_name = output_base_name.unwrap_or("QiCut-audio-stems.wav");
    let result = engine
        .export_sequence_audio_stems_grouped(
            &store,
            &project,
            sequence_id,
            output_base_name,
            QiCutAudioStemExportOptions {
                from_us,
                to_us,
                grouping: if per_track {
                    QiCutAudioStemGrouping::Track
                } else {
                    QiCutAudioStemGrouping::Role
                },
            },
        )
        .await?;
    println!("{}", serde_json::to_string_pretty(&result)?);
    Ok(ExitCode::SUCCESS)
}

fn qicut_doctor() -> anyhow::Result<ExitCode> {
    let ffmpeg = qicut_check_tool("QICUT_FFMPEG", "ffmpeg");
    let ffprobe = qicut_check_tool("QICUT_FFPROBE", "ffprobe");
    let all_available = ffmpeg.available && ffprobe.available;
    println!(
        "{}",
        serde_json::to_string_pretty(&json!({
            "product": "QiCut",
            "version": env!("CARGO_PKG_VERSION"),
            "platform": env::consts::OS,
            "architecture": env::consts::ARCH,
            "tools": {
                "ffmpeg": ffmpeg,
                "ffprobe": ffprobe
            }
        }))?
    );
    Ok(if all_available {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(2)
    })
}

fn qicut_check_tool(variable: &str, default_program: &str) -> QiCutRuntimeTool {
    let configured = env::var_os(variable);
    let program = configured
        .as_ref()
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(default_program));
    let configured_by = if configured.is_some() {
        variable.to_owned()
    } else {
        "PATH".to_owned()
    };
    match Command::new(program).arg("-version").output() {
        Ok(output) if output.status.success() => QiCutRuntimeTool {
            available: true,
            version: String::from_utf8_lossy(&output.stdout)
                .lines()
                .next()
                .map(str::to_owned),
            configured_by,
        },
        _ => QiCutRuntimeTool {
            available: false,
            version: None,
            configured_by,
        },
    }
}

fn qicut_inspect(path: &Path) -> anyhow::Result<ExitCode> {
    let store = QiCutProjectStore::open(path)?;
    let project = store.snapshot()?;
    let diagnostics = project.diagnostics();
    println!(
        "{}",
        serde_json::to_string_pretty(&json!({
            "project": project,
            "migration_report": store.migration_report()?,
            "valid": diagnostics.is_empty(),
            "diagnostics": diagnostics
        }))?
    );
    Ok(ExitCode::SUCCESS)
}

fn qicut_validate(path: &Path) -> anyhow::Result<ExitCode> {
    let store = QiCutProjectStore::open(path)?;
    let project = store.snapshot()?;
    let diagnostics = project.diagnostics();
    let valid = diagnostics.is_empty();
    println!(
        "{}",
        serde_json::to_string_pretty(&json!({
            "project_id": project.project_id,
            "revision": project.revision,
            "migration_report": store.migration_report()?,
            "valid": valid,
            "diagnostics": diagnostics
        }))?
    );
    Ok(if valid {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(2)
    })
}

fn qicut_package_export(project_path: &Path, package_path: &Path) -> anyhow::Result<ExitCode> {
    let store = QiCutProjectStore::open(project_path)?;
    let report = store.export_project_package(package_path)?;
    println!("{}", serde_json::to_string_pretty(&report)?);
    Ok(ExitCode::SUCCESS)
}

fn qicut_package_import(package_path: &Path, destination: &Path) -> anyhow::Result<ExitCode> {
    let report = QiCutProjectStore::import_project_package(package_path, destination)?;
    println!("{}", serde_json::to_string_pretty(&report)?);
    Ok(ExitCode::SUCCESS)
}

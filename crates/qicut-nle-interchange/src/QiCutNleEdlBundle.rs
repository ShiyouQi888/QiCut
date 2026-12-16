//! Bounded multi-track CMX 3600 and WebVTT handoff bundles.

use std::{
    collections::BTreeSet,
    io::{Read, Seek, SeekFrom, Write},
};

use qicut_project::{
    QiCutAudioRole, QiCutProject, QiCutTrackKind, QiCutWebVttDocument, qicut_format_webvtt_document,
};
use serde::{Deserialize, Serialize};
use zip::{CompressionMethod, ZipArchive, ZipWriter, write::SimpleFileOptions};

const QICUT_NLE_EDL_BUNDLE_MAX_TRACKS: usize = 256;
const QICUT_NLE_EDL_BUNDLE_MAX_UNCOMPRESSED_BYTES: usize = 64 * 1024 * 1024;
const QICUT_NLE_EDL_BUNDLE_MAX_MANIFEST_BYTES: usize = 4 * 1024 * 1024;
const QICUT_NLE_EDL_BUNDLE_MAX_DIAGNOSTICS_PER_TRACK: usize = 32;
const QICUT_NLE_EDL_BUNDLE_MAX_ARCHIVE_BYTES: u64 = 68 * 1024 * 1024;

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct QiCutEdlBundleTrackSummary {
    pub timeline_index: usize,
    pub track_id: String,
    pub track_name: String,
    pub kind: QiCutTrackKind,
    pub enabled: bool,
    pub muted: bool,
    pub locked: bool,
    pub audio_role_override: Option<QiCutAudioRole>,
    pub caption_language: Option<String>,
    pub caption_label: Option<String>,
    pub format: String,
    pub file_path: String,
    pub item_count: usize,
    pub event_count: usize,
    pub nominal_frame_rate: Option<u32>,
    pub drop_frame: Option<bool>,
    pub diagnostic_count: usize,
    pub diagnostics_truncated: bool,
    pub diagnostics: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct QiCutEdlBundleExportSummary {
    pub archive_bytes: u64,
    pub uncompressed_bytes: usize,
    pub edl_track_count: usize,
    pub caption_track_count: usize,
    pub event_count: usize,
    pub diagnostic_count: usize,
    pub diagnostics_truncated: bool,
    pub tracks: Vec<QiCutEdlBundleTrackSummary>,
}

#[derive(Serialize)]
struct QiCutEdlBundleManifest<'a> {
    format: &'static str,
    schema_version: u32,
    project_id: &'a str,
    sequence: QiCutEdlBundleSequence<'a>,
    tracks: &'a [QiCutEdlBundleTrackSummary],
}

#[derive(Serialize)]
struct QiCutEdlBundleSequence<'a> {
    id: &'a str,
    name: &'a str,
    width: u32,
    height: u32,
    frame_rate: qicut_project::QiCutRational,
    audio_sample_rate: u32,
    markers: &'a [qicut_project::QiCutTimelineMarker],
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct QiCutEdlBundleSequenceInfo {
    pub id: String,
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub frame_rate: qicut_project::QiCutRational,
    pub audio_sample_rate: u32,
    pub markers: Vec<qicut_project::QiCutTimelineMarker>,
}

#[derive(Deserialize)]
struct QiCutEdlBundleReadManifest {
    format: String,
    schema_version: u32,
    pub project_id: String,
    pub sequence: QiCutEdlBundleSequenceInfo,
    pub tracks: Vec<QiCutEdlBundleTrackSummary>,
}

pub struct QiCutEdlBundleDocument {
    pub summary: QiCutEdlBundleTrackSummary,
    pub text: String,
}

pub struct QiCutEdlBundleContents {
    pub project_id: String,
    pub sequence: QiCutEdlBundleSequenceInfo,
    pub documents: Vec<QiCutEdlBundleDocument>,
}

/// Read only the declared, canonical entries of a QiCut handoff; never extract ZIP paths.
pub fn qicut_read_cmx3600_edl_bundle<R: Read + Seek>(
    mut reader: R,
) -> Result<QiCutEdlBundleContents, String> {
    let size = reader
        .seek(SeekFrom::End(0))
        .map_err(|error| error.to_string())?;
    if size > QICUT_NLE_EDL_BUNDLE_MAX_ARCHIVE_BYTES {
        return Err("EDL bundle exceeds 68 MiB".to_owned());
    }
    reader
        .seek(SeekFrom::Start(0))
        .map_err(|error| error.to_string())?;
    let mut archive =
        ZipArchive::new(reader).map_err(|error| format!("Invalid EDL bundle: {error}"))?;
    if archive.len() > QICUT_NLE_EDL_BUNDLE_MAX_TRACKS + 1 {
        return Err("EDL bundle contains too many entries".to_owned());
    }
    fn read_entry<R: Read + Seek>(
        archive: &mut ZipArchive<R>,
        name: &str,
        limit: usize,
    ) -> Result<String, String> {
        let mut entry = archive
            .by_name(name)
            .map_err(|error| format!("Missing EDL bundle entry {name}: {error}"))?;
        if !entry.is_file() || entry.size() > limit as u64 {
            return Err(format!("EDL bundle entry {name} exceeds its limit"));
        }
        let mut bytes = Vec::new();
        (&mut entry)
            .take(limit as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|error| error.to_string())?;
        if bytes.len() > limit {
            return Err(format!("EDL bundle entry {name} exceeds its limit"));
        }
        String::from_utf8(bytes).map_err(|error| format!("Invalid UTF-8 in {name}: {error}"))
    }
    let manifest = read_entry(
        &mut archive,
        "QiCut-EDL-BUNDLE.json",
        QICUT_NLE_EDL_BUNDLE_MAX_MANIFEST_BYTES,
    )?;
    let manifest: QiCutEdlBundleReadManifest = serde_json::from_str(&manifest)
        .map_err(|error| format!("Invalid EDL manifest: {error}"))?;
    if manifest.format != "qicut.cmx3600_multitrack_bundle"
        || manifest.schema_version != 1
        || manifest.tracks.is_empty()
        || manifest.tracks.len() > QICUT_NLE_EDL_BUNDLE_MAX_TRACKS
        || archive.len() != manifest.tracks.len() + 1
    {
        return Err("Unsupported or incomplete EDL bundle".to_owned());
    }
    let mut ids = BTreeSet::new();
    let mut documents = Vec::new();
    let mut total = QICUT_NLE_EDL_BUNDLE_MAX_MANIFEST_BYTES;
    for (index, track) in manifest.tracks.into_iter().enumerate() {
        let captions = track.kind == QiCutTrackKind::Captions;
        let expected = format!(
            "tracks/track-{:03}.{}",
            index + 1,
            if captions { "vtt" } else { "edl" }
        );
        if track.timeline_index != index
            || track.file_path != expected
            || !ids.insert(track.track_id.clone())
            || track.format != if captions { "webvtt" } else { "cmx3600_edl" }
        {
            return Err("Invalid EDL bundle track manifest".to_owned());
        }
        let text = read_entry(&mut archive, &expected, super::QICUT_NLE_EDL_MAX_BYTES)?;
        total = total
            .checked_add(text.len())
            .filter(|size| *size <= QICUT_NLE_EDL_BUNDLE_MAX_UNCOMPRESSED_BYTES)
            .ok_or_else(|| "EDL bundle exceeds 64 MiB".to_owned())?;
        documents.push(QiCutEdlBundleDocument {
            summary: track,
            text,
        });
    }
    Ok(QiCutEdlBundleContents {
        project_id: manifest.project_id,
        sequence: manifest.sequence,
        documents,
    })
}

/// Write one ordered EDL per media track and WebVTT per caption track into a single bounded ZIP.
/// Track state and per-track losses are retained in the root `QiCut-EDL-BUNDLE.json` manifest.
pub fn qicut_write_cmx3600_edl_bundle<W: Write + Seek>(
    project: &QiCutProject,
    sequence_id: &str,
    writer: W,
) -> Result<QiCutEdlBundleExportSummary, String> {
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .ok_or_else(|| format!("Sequence '{sequence_id}' was not found"))?;
    if sequence.tracks.is_empty() {
        return Err("The selected sequence has no tracks to export".to_owned());
    }
    if sequence.tracks.len() > QICUT_NLE_EDL_BUNDLE_MAX_TRACKS {
        return Err(format!(
            "The selected sequence has {} tracks; a multitrack EDL bundle supports at most {QICUT_NLE_EDL_BUNDLE_MAX_TRACKS}",
            sequence.tracks.len()
        ));
    }

    let mut export_project = project.clone();
    let mut archive = ZipWriter::new(writer);
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let mut tracks = Vec::with_capacity(sequence.tracks.len());
    let mut uncompressed_bytes = 0_usize;
    let mut edl_track_count = 0_usize;
    let mut caption_track_count = 0_usize;
    let mut event_count = 0_usize;
    let mut diagnostic_count = 0_usize;
    let mut diagnostics_truncated = false;

    for (track_index, source_track) in sequence.tracks.iter().enumerate() {
        let file_path = if source_track.kind == QiCutTrackKind::Captions {
            format!("tracks/track-{:03}.vtt", track_index + 1)
        } else {
            format!("tracks/track-{:03}.edl", track_index + 1)
        };
        let mut summary = QiCutEdlBundleTrackSummary {
            timeline_index: track_index,
            track_id: source_track.id.clone(),
            track_name: source_track.name.clone(),
            kind: source_track.kind,
            enabled: source_track.enabled,
            muted: source_track.muted,
            locked: source_track.locked,
            audio_role_override: source_track.audio_role_override,
            caption_language: source_track.caption_language.clone(),
            caption_label: source_track.caption_label.clone(),
            format: if source_track.kind == QiCutTrackKind::Captions {
                "webvtt"
            } else {
                "cmx3600_edl"
            }
            .to_owned(),
            file_path: file_path.clone(),
            item_count: if source_track.kind == QiCutTrackKind::Captions {
                source_track.captions.len()
            } else {
                source_track.clips.len()
            },
            event_count: 0,
            nominal_frame_rate: None,
            drop_frame: None,
            diagnostic_count: 0,
            diagnostics_truncated: false,
            diagnostics: Vec::new(),
        };

        let document = if source_track.kind == QiCutTrackKind::Captions {
            qicut_format_webvtt_document(&QiCutWebVttDocument {
                header: source_track.caption_header.clone(),
                notes: source_track.caption_notes.clone(),
                regions: source_track.caption_regions.clone(),
                styles: source_track.caption_styles.clone(),
                cues: source_track.captions.clone(),
            })
        } else {
            let export_track = export_project
                .sequences
                .iter_mut()
                .find(|sequence| sequence.id == sequence_id)
                .and_then(|sequence| {
                    sequence
                        .tracks
                        .iter_mut()
                        .find(|track| track.id == source_track.id)
                })
                .ok_or_else(|| {
                    format!(
                        "Track '{}' disappeared from the export snapshot",
                        source_track.id
                    )
                })?;
            export_track.enabled = true;
            export_track.muted = false;
            let edl =
                super::qicut_render_cmx3600_edl(&export_project, sequence_id, &source_track.id)?;
            summary.event_count = edl.event_count;
            summary.nominal_frame_rate = Some(edl.nominal_frame_rate);
            summary.drop_frame = Some(edl.drop_frame);
            summary.diagnostic_count = edl.diagnostics.len();
            summary.diagnostics_truncated =
                summary.diagnostic_count > QICUT_NLE_EDL_BUNDLE_MAX_DIAGNOSTICS_PER_TRACK;
            summary.diagnostics = edl
                .diagnostics
                .into_iter()
                .take(QICUT_NLE_EDL_BUNDLE_MAX_DIAGNOSTICS_PER_TRACK)
                .collect();
            diagnostic_count = diagnostic_count.saturating_add(summary.diagnostic_count);
            diagnostics_truncated |= summary.diagnostics_truncated;
            event_count = event_count.saturating_add(summary.event_count);
            edl_track_count += 1;
            edl.text
        };

        let document_bytes = document.as_bytes();
        uncompressed_bytes = uncompressed_bytes
            .checked_add(document_bytes.len())
            .filter(|bytes| *bytes <= QICUT_NLE_EDL_BUNDLE_MAX_UNCOMPRESSED_BYTES)
            .ok_or_else(|| {
                format!(
                    "Multitrack EDL bundle contents exceed {} MiB",
                    QICUT_NLE_EDL_BUNDLE_MAX_UNCOMPRESSED_BYTES >> 20
                )
            })?;
        archive
            .start_file(&file_path, options)
            .map_err(|error| format!("Could not add '{file_path}' to the EDL bundle: {error}"))?;
        archive
            .write_all(document_bytes)
            .map_err(|error| format!("Could not write '{file_path}' to the EDL bundle: {error}"))?;

        if source_track.kind == QiCutTrackKind::Captions {
            caption_track_count += 1;
        }

        tracks.push(summary);
    }

    let manifest = QiCutEdlBundleManifest {
        format: "qicut.cmx3600_multitrack_bundle",
        schema_version: 1,
        project_id: &project.project_id,
        sequence: QiCutEdlBundleSequence {
            id: &sequence.id,
            name: &sequence.name,
            width: sequence.width,
            height: sequence.height,
            frame_rate: sequence.frame_rate,
            audio_sample_rate: sequence.audio_sample_rate,
            markers: &sequence.markers,
        },
        tracks: &tracks,
    };
    let manifest_bytes = serde_json::to_vec_pretty(&manifest).map_err(|error| error.to_string())?;
    if manifest_bytes.len() > QICUT_NLE_EDL_BUNDLE_MAX_MANIFEST_BYTES {
        return Err("Multitrack EDL bundle manifest exceeds 4 MiB".to_owned());
    }
    uncompressed_bytes = uncompressed_bytes
        .checked_add(manifest_bytes.len())
        .filter(|bytes| *bytes <= QICUT_NLE_EDL_BUNDLE_MAX_UNCOMPRESSED_BYTES)
        .ok_or_else(|| {
            format!(
                "Multitrack EDL bundle contents exceed {} MiB",
                QICUT_NLE_EDL_BUNDLE_MAX_UNCOMPRESSED_BYTES >> 20
            )
        })?;
    archive
        .start_file("QiCut-EDL-BUNDLE.json", options)
        .map_err(|error| format!("Could not add the EDL bundle manifest: {error}"))?;
    archive
        .write_all(&manifest_bytes)
        .map_err(|error| format!("Could not write the EDL bundle manifest: {error}"))?;
    let mut writer = archive
        .finish()
        .map_err(|error| format!("Could not finish the multitrack EDL ZIP: {error}"))?;
    let archive_bytes = writer
        .seek(SeekFrom::End(0))
        .map_err(|error| format!("Could not measure the multitrack EDL ZIP: {error}"))?;
    if archive_bytes > QICUT_NLE_EDL_BUNDLE_MAX_ARCHIVE_BYTES {
        return Err(format!(
            "Multitrack EDL ZIP exceeds the {} MiB archive bound",
            QICUT_NLE_EDL_BUNDLE_MAX_ARCHIVE_BYTES >> 20
        ));
    }

    Ok(QiCutEdlBundleExportSummary {
        archive_bytes,
        uncompressed_bytes,
        edl_track_count,
        caption_track_count,
        event_count,
        diagnostic_count,
        diagnostics_truncated,
        tracks,
    })
}

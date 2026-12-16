//! Bounded planning for multiple CMX 3600 track documents.

use std::collections::{BTreeMap, BTreeSet};

use qicut_project::QiCutClip;

use super::{QiCutEdlTransition, qicut_import_cmx3600_edl_in_namespace};

const QICUT_NLE_EDL_TRACKS_MAX_TRACKS: usize = 256;
const QICUT_NLE_EDL_TRACKS_MAX_TEXT_BYTES_PER_TRACK: usize = 256 * 1024;
const QICUT_NLE_EDL_TRACKS_MAX_TEXT_BYTES: usize = 64 * 1024 * 1024;
const QICUT_NLE_EDL_TRACKS_MAX_TOTAL_EVENTS: usize = 999;

pub struct QiCutEdlTrackImportRequest<'a> {
    pub track_id: &'a str,
    pub clip_id_prefix: &'a str,
    pub edl: &'a str,
    pub reel_asset_map: &'a BTreeMap<String, String>,
}

#[derive(Debug)]
pub struct QiCutEdlTrackImportSummary {
    pub track_id: String,
    pub event_count: usize,
    pub transition_count: usize,
    pub clip_ids: Vec<String>,
    pub transition_ids: Vec<String>,
    pub nominal_frame_rate: u32,
    pub drop_frame: bool,
    pub diagnostics: Vec<String>,
    pub reel_asset_bindings: Vec<(String, String)>,
}

#[derive(Debug)]
pub struct QiCutEdlTrackImportResult {
    pub track_id: String,
    pub clips: Vec<QiCutClip>,
    pub transitions: Vec<QiCutEdlTransition>,
    pub summary: QiCutEdlTrackImportSummary,
}

#[derive(Debug)]
pub struct QiCutEdlTracksImport {
    pub tracks: Vec<QiCutEdlTrackImportResult>,
    pub event_count: usize,
    pub transition_count: usize,
}

#[derive(Debug)]
pub struct QiCutEdlTimelineImportBatches {
    pub clip_batches: Vec<(String, Vec<QiCutClip>)>,
    pub transitions: Vec<QiCutEdlTransition>,
    pub track_summaries: Vec<QiCutEdlTrackImportSummary>,
}

impl QiCutEdlTracksImport {
    pub fn into_timeline_batches(self) -> QiCutEdlTimelineImportBatches {
        let mut clip_batches = Vec::with_capacity(self.tracks.len());
        let mut transitions = Vec::with_capacity(self.transition_count);
        let mut track_summaries = Vec::with_capacity(self.tracks.len());
        for mut track in self.tracks {
            clip_batches.push((track.track_id.clone(), std::mem::take(&mut track.clips)));
            transitions.append(&mut track.transitions);
            track_summaries.push(track.summary);
        }
        QiCutEdlTimelineImportBatches {
            clip_batches,
            transitions,
            track_summaries,
        }
    }
}
/// Parse a set of mapped EDL documents as one bounded multi-track import plan.
/// The caller submits all returned content through one core transaction.
pub fn qicut_import_cmx3600_edl_tracks(
    project: &qicut_project::QiCutProject,
    sequence_id: &str,
    tracks: &[QiCutEdlTrackImportRequest<'_>],
) -> Result<QiCutEdlTracksImport, String> {
    if tracks.is_empty() || tracks.len() > QICUT_NLE_EDL_TRACKS_MAX_TRACKS {
        return Err(format!(
            "EDL track import must contain 1-{} track documents",
            QICUT_NLE_EDL_TRACKS_MAX_TRACKS
        ));
    }

    let mut target_track_ids = BTreeSet::new();
    let mut clip_id_prefixes = BTreeSet::new();
    let mut total_text_bytes = 0_usize;
    let mut event_count = 0_usize;
    let mut transition_count = 0_usize;
    let mut imported_tracks = Vec::with_capacity(tracks.len());
    let namespace = format!("edl-tracks:{}", tracks[0].clip_id_prefix);

    for source in tracks {
        if !target_track_ids.insert(source.track_id) {
            return Err(format!(
                "More than one EDL document targets track '{}'",
                source.track_id
            ));
        }
        if !clip_id_prefixes.insert(source.clip_id_prefix) {
            return Err(format!(
                "Each EDL document requires a distinct clip_id_prefix; '{}' is repeated",
                source.clip_id_prefix
            ));
        }
        if source.edl.len() > QICUT_NLE_EDL_TRACKS_MAX_TEXT_BYTES_PER_TRACK {
            return Err(format!(
                "EDL text for track {0} exceeds {1} KiB",
                source.track_id,
                QICUT_NLE_EDL_TRACKS_MAX_TEXT_BYTES_PER_TRACK >> 10
            ));
        }
        total_text_bytes = total_text_bytes
            .checked_add(source.edl.len())
            .filter(|bytes| *bytes <= QICUT_NLE_EDL_TRACKS_MAX_TEXT_BYTES)
            .ok_or_else(|| {
                format!(
                    "Combined EDL text exceeds {} MiB",
                    QICUT_NLE_EDL_TRACKS_MAX_TEXT_BYTES >> 20
                )
            })?;

        let imported = qicut_import_cmx3600_edl_in_namespace(
            project,
            sequence_id,
            source.track_id,
            source.clip_id_prefix,
            source.edl,
            source.reel_asset_map,
            &namespace,
        )?;
        event_count = event_count
            .checked_add(imported.clips.len())
            .filter(|count| *count <= QICUT_NLE_EDL_TRACKS_MAX_TOTAL_EVENTS)
            .ok_or_else(|| {
                format!(
                    "Combined EDL import is limited to {} events",
                    QICUT_NLE_EDL_TRACKS_MAX_TOTAL_EVENTS
                )
            })?;
        transition_count = transition_count.saturating_add(imported.transitions.len());
        let track_transition_count = imported.transitions.len();
        let summary = QiCutEdlTrackImportSummary {
            track_id: source.track_id.to_owned(),
            event_count: imported.clips.len(),
            transition_count: track_transition_count,
            clip_ids: imported.clips.iter().map(|clip| clip.id.clone()).collect(),
            transition_ids: imported
                .transitions
                .iter()
                .map(|transition| transition.transition_id.clone())
                .collect(),
            nominal_frame_rate: imported.nominal_frame_rate,
            drop_frame: imported.drop_frame,
            diagnostics: imported.diagnostics,
            reel_asset_bindings: imported.reel_asset_bindings,
        };
        imported_tracks.push(QiCutEdlTrackImportResult {
            track_id: source.track_id.to_owned(),
            clips: imported.clips,
            transitions: imported.transitions,
            summary,
        });
    }

    Ok(QiCutEdlTracksImport {
        tracks: imported_tracks,
        event_count,
        transition_count,
    })
}

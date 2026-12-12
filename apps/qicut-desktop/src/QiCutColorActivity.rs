use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::Arc;

use qicut_project::{
    QiCutClipColorGrade, QiCutColorGradeLayer, QiCutEffect, QiCutProject, QiCutTrackKind,
};

const QICUT_COLOR_ACTIVITY_LIMIT: usize = 6;
const QICUT_COLOR_ACTIVITY_MERGE_WINDOW_MS: u128 = 2_500;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::qicut_window) enum QiCutColorActivityActor {
    You,
    External,
}

#[derive(Clone, Debug)]
pub(in crate::qicut_window) struct QiCutColorActivityEntry {
    pub(in crate::qicut_window) at_ms: u128,
    pub(in crate::qicut_window) actor: QiCutColorActivityActor,
    pub(in crate::qicut_window) shots: Vec<(String, String)>,
    pub(in crate::qicut_window) summary: String,
}

#[derive(Clone, Debug, PartialEq)]
struct QiCutColorActivityGrade {
    local: QiCutClipColorGrade,
    shared: Vec<Arc<QiCutColorGradeLayer>>,
}

pub(super) fn qicut_record_color_activity(
    entries: &mut VecDeque<QiCutColorActivityEntry>,
    before: &QiCutProject,
    after: &QiCutProject,
    sequence_id: Option<&str>,
    actor: QiCutColorActivityActor,
    summary: &str,
    at_ms: u128,
) {
    let Some(sequence_id) = sequence_id else {
        return;
    };
    let changed_shots = qicut_changed_color_shots(before, after, sequence_id);
    if changed_shots.is_empty() {
        return;
    }

    let summary = summary.chars().take(160).collect::<String>();
    if let Some(latest) = entries.back_mut()
        && latest.actor == actor
        && at_ms.saturating_sub(latest.at_ms) <= QICUT_COLOR_ACTIVITY_MERGE_WINDOW_MS
    {
        let mut known_ids = latest
            .shots
            .iter()
            .map(|(clip_id, _)| clip_id.clone())
            .collect::<BTreeSet<_>>();
        latest.shots.extend(
            changed_shots
                .into_iter()
                .filter(|(clip_id, _)| known_ids.insert(clip_id.clone())),
        );
        latest.at_ms = at_ms;
        latest.summary = summary;
        return;
    }

    entries.push_back(QiCutColorActivityEntry {
        at_ms,
        actor,
        shots: changed_shots,
        summary,
    });
    while entries.len() > QICUT_COLOR_ACTIVITY_LIMIT {
        entries.pop_front();
    }
}

pub(super) fn qicut_color_activity_age_label(at_ms: u128, now_ms: u128) -> String {
    let seconds = now_ms.saturating_sub(at_ms) / 1_000;
    match seconds {
        0 => "now".to_owned(),
        1..=59 => format!("{seconds}s ago"),
        60..=3_599 => format!("{}m ago", seconds / 60),
        3_600..=86_399 => format!("{}h ago", seconds / 3_600),
        _ => format!("{}d ago", seconds / 86_400),
    }
}

fn qicut_changed_color_shots(
    before: &QiCutProject,
    after: &QiCutProject,
    sequence_id: &str,
) -> Vec<(String, String)> {
    let previous = qicut_color_activity_grades(before, sequence_id);
    let current = qicut_color_activity_grades(after, sequence_id);
    previous
        .iter()
        .filter_map(|(clip_id, (_, _, previous_grade))| {
            let (name, _, current_grade) = current.get(clip_id)?;
            (previous_grade != current_grade).then(|| (clip_id.clone(), name.clone()))
        })
        .collect()
}

fn qicut_color_activity_grades(
    project: &QiCutProject,
    sequence_id: &str,
) -> BTreeMap<String, (String, String, QiCutColorActivityGrade)> {
    let Some(sequence) = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
    else {
        return BTreeMap::new();
    };
    let shared_layers = project
        .color_grade_layers
        .iter()
        .map(|layer| (layer.id.as_str(), Arc::new(layer.clone())))
        .collect::<BTreeMap<_, _>>();
    let assets = project
        .assets
        .iter()
        .map(|asset| (asset.id.as_str(), asset))
        .collect::<BTreeMap<_, _>>();
    let mut grades = BTreeMap::new();

    for track in &sequence.tracks {
        if !matches!(track.kind, QiCutTrackKind::Video | QiCutTrackKind::Overlay) {
            continue;
        }
        for clip in &track.clips {
            let clip_name = match &clip.source {
                qicut_project::QiCutClipSource::Asset { asset_id } => assets
                    .get(asset_id.as_str())
                    .map(|asset| {
                        asset
                            .metadata
                            .display_name
                            .as_deref()
                            .filter(|name| !name.trim().is_empty())
                            .map(str::to_owned)
                            .unwrap_or_else(|| {
                                std::path::Path::new(&asset.relative_path)
                                    .file_stem()
                                    .map_or_else(
                                        || asset.relative_path.clone(),
                                        |stem| stem.to_string_lossy().into_owned(),
                                    )
                            })
                    })
                    .unwrap_or_else(|| clip.id.clone()),
                qicut_project::QiCutClipSource::Composition { composition_id } => project
                    .compositions
                    .iter()
                    .find(|composition| composition.id == *composition_id)
                    .map_or_else(
                        || "Composition".to_owned(),
                        |composition| composition.name.clone(),
                    ),
            };
            let shared = clip
                .visual
                .color_grade_layer_ids
                .iter()
                .filter_map(|id| shared_layers.get(id.as_str()).map(Arc::clone))
                .collect::<Vec<_>>();
            let local = QiCutClipColorGrade {
                color_adjust: clip.visual.color_adjust.clone(),
                color_wheels: *clip.visual.color_wheels,
                color_effects: clip
                    .visual
                    .effects
                    .iter()
                    .filter(|effect| qicut_is_color_grade_effect(effect))
                    .cloned()
                    .collect(),
            };
            grades.insert(
                clip.id.clone(),
                (
                    format!("{} · {clip_name}", sequence.name),
                    clip_name,
                    QiCutColorActivityGrade { local, shared },
                ),
            );
        }
    }
    grades
}

fn qicut_is_color_grade_effect(effect: &QiCutEffect) -> bool {
    matches!(
        effect,
        QiCutEffect::Brightness { .. }
            | QiCutEffect::Contrast { .. }
            | QiCutEffect::Saturation { .. }
            | QiCutEffect::Gamma { .. }
            | QiCutEffect::Hue { .. }
            | QiCutEffect::FilterBrightness { .. }
            | QiCutEffect::FilterContrast { .. }
            | QiCutEffect::FilterSaturation { .. }
            | QiCutEffect::FilterGrayscale { .. }
            | QiCutEffect::FilterSepia { .. }
            | QiCutEffect::FilterInvert { .. }
            | QiCutEffect::OpenFilmFilter { .. }
            | QiCutEffect::RgbCurves { .. }
            | QiCutEffect::HueCurves { .. }
            | QiCutEffect::ColorMatch { .. }
            | QiCutEffect::ColorInputTransform { .. }
            | QiCutEffect::ColorOutputTransform { .. }
            | QiCutEffect::Lut3d { .. }
    )
}

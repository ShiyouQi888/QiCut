//! Bounded migration of OpenFilm Studio's project-local timeline markers.

use std::{collections::BTreeSet, fs, io::Read, path::Path};

use qicut_project::{
    QICUT_TIMELINE_MARKER_LIMIT, QICUT_TIMELINE_MARKER_NAME_LIMIT, QiCutDiagnostic,
    QiCutTimelineMarker, QiCutTimelineMarkerAnchor, QiCutTimelineMarkerColor,
};
use serde_json::{Value, json};

const QICUT_OPENFILM_MARKERS_PATH: &str = ".film/markers.json";
const QICUT_OPENFILM_MARKERS_MAX_BYTES: u64 = 1_048_576;
const QICUT_OPENFILM_MARKER_ID_MAX_BYTES: usize = 64;

pub(super) struct QiCutOpenFilmMarkerImport {
    pub(super) markers: Vec<QiCutTimelineMarker>,
    pub(super) diagnostics: Vec<QiCutDiagnostic>,
}

pub(super) struct QiCutOpenFilmMarkerExport {
    pub(super) contents: Vec<u8>,
    pub(super) diagnostics: Vec<String>,
}

pub(super) fn qicut_import_openfilm_markers(
    root: &Path,
    used_ids: &mut BTreeSet<String>,
    clip_ids: &std::collections::HashMap<String, String>,
) -> QiCutOpenFilmMarkerImport {
    let mut result = QiCutOpenFilmMarkerImport {
        markers: Vec::new(),
        diagnostics: Vec::new(),
    };
    let source_path = root.join(".film").join("markers.json");
    let canonical_root = match fs::canonicalize(root) {
        Ok(path) => path,
        Err(_) => return result,
    };
    let canonical_source = match fs::canonicalize(&source_path) {
        Ok(path) => path,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return result,
        Err(error) => {
            result.diagnostics.push(qicut_marker_diagnostic(
                "openfilm_markers_read_failed",
                format!("Could not read {QICUT_OPENFILM_MARKERS_PATH}: {error}"),
            ));
            return result;
        }
    };
    if !canonical_source.starts_with(&canonical_root) {
        result.diagnostics.push(qicut_marker_diagnostic(
            "openfilm_markers_path_escape",
            "The OpenFilm marker file resolves outside the selected project directory.",
        ));
        return result;
    }
    let metadata = match fs::metadata(&canonical_source) {
        Ok(metadata) if metadata.is_file() => metadata,
        Ok(_) => return result,
        Err(error) => {
            result.diagnostics.push(qicut_marker_diagnostic(
                "openfilm_markers_read_failed",
                format!("Could not inspect {QICUT_OPENFILM_MARKERS_PATH}: {error}"),
            ));
            return result;
        }
    };
    if metadata.len() > QICUT_OPENFILM_MARKERS_MAX_BYTES {
        result.diagnostics.push(qicut_marker_diagnostic(
            "openfilm_markers_too_large",
            "OpenFilm marker data exceeds the 1 MiB migration limit.",
        ));
        return result;
    }
    let mut bytes = Vec::with_capacity(metadata.len() as usize);
    let read_result = fs::File::open(&canonical_source).and_then(|file| {
        file.take(QICUT_OPENFILM_MARKERS_MAX_BYTES + 1)
            .read_to_end(&mut bytes)
    });
    if let Err(error) = read_result {
        result.diagnostics.push(qicut_marker_diagnostic(
            "openfilm_markers_read_failed",
            format!("Could not read {QICUT_OPENFILM_MARKERS_PATH}: {error}"),
        ));
        return result;
    }
    if bytes.len() as u64 > QICUT_OPENFILM_MARKERS_MAX_BYTES {
        result.diagnostics.push(qicut_marker_diagnostic(
            "openfilm_markers_too_large",
            "OpenFilm marker data exceeds the 1 MiB migration limit.",
        ));
        return result;
    }
    let raw: Value = match serde_json::from_slice(&bytes) {
        Ok(value) => value,
        Err(error) => {
            result.diagnostics.push(qicut_marker_diagnostic(
                "openfilm_markers_invalid_json",
                format!("OpenFilm marker data is not valid UTF-8 JSON: {error}"),
            ));
            return result;
        }
    };
    let Some(entries) = raw.as_array() else {
        result.diagnostics.push(qicut_marker_diagnostic(
            "openfilm_markers_invalid_shape",
            "OpenFilm marker data must be an array.",
        ));
        return result;
    };
    let mut source_ids = BTreeSet::new();
    for (index, entry) in entries.iter().enumerate() {
        if result.markers.len() >= QICUT_TIMELINE_MARKER_LIMIT {
            result.diagnostics.push(qicut_marker_diagnostic(
                "openfilm_marker_limit_reached",
                "Only the first 1000 valid OpenFilm markers can be imported.",
            ));
            break;
        }
        let Some(object) = entry.as_object() else {
            result.diagnostics.push(qicut_marker_entry_diagnostic(
                index,
                "Marker entries must be JSON objects.",
            ));
            continue;
        };
        let Some(source_id) = object.get("id").and_then(Value::as_str) else {
            result.diagnostics.push(qicut_marker_entry_diagnostic(
                index,
                "Marker ID must be a non-empty string of at most 64 bytes.",
            ));
            continue;
        };
        if source_id.is_empty()
            || source_id.len() > QICUT_OPENFILM_MARKER_ID_MAX_BYTES
            || !source_ids.insert(source_id.to_owned())
        {
            result.diagnostics.push(qicut_marker_entry_diagnostic(
                index,
                "Marker ID is empty, too long, or duplicated.",
            ));
            continue;
        }
        let anchor = match object.get("clip") {
            None | Some(Value::Null) => None,
            Some(Value::String(source_clip_id)) => {
                let Some(clip_id) = clip_ids.get(source_clip_id) else {
                    result.diagnostics.push(qicut_marker_entry_diagnostic(
                        index,
                        format!("Clip-local marker references an unmapped film.html clip ID '{source_clip_id}'."),
                    ));
                    continue;
                };
                Some(clip_id.clone())
            }
            Some(_) => {
                result.diagnostics.push(qicut_marker_entry_diagnostic(
                    index,
                    "Marker clip must be a string or null.",
                ));
                continue;
            }
        };
        let Some(seconds) = object.get("t").and_then(Value::as_f64) else {
            result.diagnostics.push(qicut_marker_entry_diagnostic(
                index,
                "Marker time must be a finite, non-negative number of seconds.",
            ));
            continue;
        };
        if !seconds.is_finite() || seconds < 0.0 || seconds > u64::MAX as f64 / 1_000_000.0 {
            result.diagnostics.push(qicut_marker_entry_diagnostic(
                index,
                "Marker time must fit QiCut's integer-microsecond timeline.",
            ));
            continue;
        }
        let source_time_us = (seconds * 1_000_000.0).round() as u64;
        let anchor = match anchor {
            Some(clip_id) => QiCutTimelineMarkerAnchor::Clip {
                clip_id,
                source_time_us,
            },
            None => QiCutTimelineMarkerAnchor::Sequence {
                time_us: source_time_us,
            },
        };
        let name = object
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .map(|name| {
                name.chars()
                    .filter(|character| !character.is_control())
                    .take(QICUT_TIMELINE_MARKER_NAME_LIMIT)
                    .collect::<String>()
            })
            .filter(|name| !name.is_empty());
        let color = match object.get("color").and_then(Value::as_str) {
            Some("green") => QiCutTimelineMarkerColor::Green,
            Some("yellow") => QiCutTimelineMarkerColor::Yellow,
            Some("orange") => QiCutTimelineMarkerColor::Orange,
            Some("red") => QiCutTimelineMarkerColor::Red,
            Some("purple") => QiCutTimelineMarkerColor::Purple,
            _ => QiCutTimelineMarkerColor::Blue,
        };
        let id = qicut_imported_marker_id(source_id, used_ids);
        result.markers.push(QiCutTimelineMarker {
            id,
            anchor,
            name,
            color,
        });
    }
    result
}

pub(super) fn qicut_export_openfilm_markers(
    markers: &[QiCutTimelineMarker],
) -> Result<Option<QiCutOpenFilmMarkerExport>, String> {
    if markers.is_empty() {
        return Ok(None);
    }
    if markers.len() > QICUT_TIMELINE_MARKER_LIMIT {
        return Err(format!(
            "sequence contains more than {} timeline markers",
            QICUT_TIMELINE_MARKER_LIMIT
        ));
    }
    let mut ids = BTreeSet::new();
    let mut diagnostics = Vec::new();
    let mut values = Vec::with_capacity(markers.len());
    for marker in markers {
        let id = qicut_openfilm_marker_id(&marker.id, &mut ids);
        if id != marker.id {
            diagnostics.push(format!(
                "Timeline marker '{}' received a compatible OpenFilm ID '{}' during export.",
                marker.id, id
            ));
        }
        let (time_us, clip) = match &marker.anchor {
            QiCutTimelineMarkerAnchor::Sequence { time_us } => (*time_us, None),
            QiCutTimelineMarkerAnchor::Clip {
                clip_id,
                source_time_us,
            } => (*source_time_us, Some(clip_id.as_str())),
        };
        let milliseconds = time_us.saturating_add(500) / 1_000;
        let rounded_time_us = milliseconds.saturating_mul(1_000);
        if rounded_time_us != time_us {
            diagnostics.push(format!(
                "Timeline marker '{}' was rounded to OpenFilm's one-millisecond time precision.",
                marker.id
            ));
        }
        let color = match marker.color {
            QiCutTimelineMarkerColor::Blue => "blue",
            QiCutTimelineMarkerColor::Green => "green",
            QiCutTimelineMarkerColor::Yellow => "yellow",
            QiCutTimelineMarkerColor::Orange => "orange",
            QiCutTimelineMarkerColor::Red => "red",
            QiCutTimelineMarkerColor::Purple => "purple",
        };
        let mut value = json!({
            "id": id,
            "t": milliseconds as f64 / 1_000.0,
            "name": marker.name,
            "color": color
        });
        if let Some(clip) = clip {
            value["clip"] = json!(clip);
        }
        values.push(value);
    }
    let contents = serde_json::to_vec_pretty(&values)
        .map_err(|error| format!("could not serialize OpenFilm timeline markers: {error}"))?;
    if contents.len() as u64 > QICUT_OPENFILM_MARKERS_MAX_BYTES {
        return Err("OpenFilm timeline markers exceed the 1 MiB package limit".to_owned());
    }
    Ok(Some(QiCutOpenFilmMarkerExport {
        contents,
        diagnostics,
    }))
}

fn qicut_imported_marker_id(source_id: &str, used_ids: &mut BTreeSet<String>) -> String {
    let stem = source_id
        .bytes()
        .map(|byte| {
            if byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.') {
                byte as char
            } else {
                '_'
            }
        })
        .collect::<String>();
    let base = format!("openfilm_marker_{stem}");
    let mut id = base.clone();
    let mut ordinal = 2_u32;
    while !used_ids.insert(id.clone()) {
        id = format!("{base}_{ordinal}");
        ordinal += 1;
    }
    id
}

fn qicut_openfilm_marker_id(source_id: &str, used_ids: &mut BTreeSet<String>) -> String {
    if source_id.len() <= QICUT_OPENFILM_MARKER_ID_MAX_BYTES
        && used_ids.insert(source_id.to_owned())
    {
        return source_id.to_owned();
    }
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in source_id.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    let base = format!("qicut_{hash:016x}");
    let mut id = base.clone();
    let mut ordinal = 2_u32;
    while !used_ids.insert(id.clone()) {
        id = format!("{base}_{ordinal}");
        ordinal += 1;
    }
    id
}

fn qicut_marker_diagnostic(code: &str, message: impl Into<String>) -> QiCutDiagnostic {
    QiCutDiagnostic {
        code: code.to_owned(),
        path: QICUT_OPENFILM_MARKERS_PATH.to_owned(),
        message: message.into(),
    }
}

fn qicut_marker_entry_diagnostic(index: usize, message: impl Into<String>) -> QiCutDiagnostic {
    qicut_marker_diagnostic(
        "openfilm_marker_skipped",
        format!("Marker {}: {}", index + 1, message.into()),
    )
}

//! Build a bounded, host-renderable form from OpenFilm's live media-model specification.

use serde_json::{Value, json};

use qicut_services::QiCutOpenFilmModel;

const QICUT_OPENFILM_IMAGE_RATIOS: &[&str] = &["16:9", "9:16", "1:1", "4:3", "3:4", "3:2", "2:3"];
const QICUT_OPENFILM_VIDEO_RATIOS: &[&str] = &["16:9", "9:16", "1:1", "4:3", "3:4", "21:9"];

pub(super) fn qicut_openfilm_model_form(verb: &str, model: &QiCutOpenFilmModel) -> Value {
    let spec = model.spec.as_ref().and_then(Value::as_object);
    let mut fields = if matches!(verb, "voice" | "asr") {
        Vec::new()
    } else {
        vec![qicut_argument_field(
            "out",
            "Output name",
            "string",
            true,
            "Short filename stem for the generated result.",
        )]
    };
    let mut asset_inputs = Vec::new();
    let mut add_prompt = |name: &str, title: &str| {
        fields.push(qicut_argument_field(
            name,
            title,
            "string",
            true,
            "Describe the requested media. This text is sent to the selected provider.",
        ));
    };

    match verb {
        "tts" => {
            add_prompt("text", "Spoken text");
            fields.push(qicut_argument_field(
                "voice",
                "Voice ID",
                "string",
                false,
                "Provider voice ID. Leave empty when the model chooses its default voice.",
            ));
            if matches!(model.clones.as_deref(), Some("also" | "only")) {
                asset_inputs.push(qicut_asset_field(
                    "voice-sample",
                    "Voice sample",
                    "audio",
                    1,
                    model.clones.as_deref() == Some("only"),
                    "Reference recording used by voice-clone-capable models.",
                ));
            }
        }
        "voice" => {
            fields.push(qicut_argument_field(
                "language",
                "Language",
                "string",
                false,
                "Optional language filter for the provider voice catalog.",
            ));
            fields.push(qicut_argument_field(
                "gender",
                "Gender",
                "string",
                false,
                "Optional provider voice catalog filter.",
            ));
            fields.push(qicut_argument_field(
                "prompt",
                "Voice search",
                "string",
                false,
                "Optional text used to find a matching provider voice.",
            ));
            fields.push(json!({
                "name": "limit",
                "title": "Result limit",
                "scope": "arguments",
                "type": "integer",
                "minimum": 1,
                "maximum": 100,
                "default": 5,
                "required": false,
                "description": "Maximum number of voices to return."
            }));
        }
        "sfx" | "music" => {
            add_prompt("prompt", "Description");
            let default_range = if verb == "music" {
                (3.0, 300.0)
            } else {
                (0.5, 22.0)
            };
            if let Some(field) =
                qicut_duration_field("sec", "Duration (seconds)", spec, default_range)
            {
                fields.push(field);
            }
        }
        "asr" => {
            asset_inputs.push(qicut_asset_field(
                "src",
                "Source recording",
                "audio_or_video",
                1,
                true,
                "Registered QiCut audio or video asset to transcribe.",
            ));
            fields.push(qicut_argument_field(
                "force",
                "Force transcription",
                "boolean",
                false,
                "Request transcription even when an existing transcript is available.",
            ));
        }
        "image-search" => {
            add_prompt("prompt", "Search query");
            fields.push(json!({
                "name": "n",
                "title": "Result count",
                "scope": "arguments",
                "type": "integer",
                "minimum": 1,
                "maximum": 20,
                "default": 5,
                "required": false
            }));
            fields.push(json!({
                "name": "orientation",
                "title": "Orientation",
                "scope": "arguments",
                "type": "string",
                "enum": ["landscape", "portrait", "square"],
                "required": false
            }));
        }
        "image" => {
            add_prompt("prompt", "Image prompt");
            fields.push(qicut_choice_field(
                "ratio",
                "Aspect ratio",
                spec,
                "ratios",
                QICUT_OPENFILM_IMAGE_RATIOS,
            ));
            qicut_optional_choices(&mut fields, spec, "quality", "Quality", "qualities");
            qicut_optional_choices(&mut fields, spec, "size", "Image size", "sizes");
            qicut_optional_choices(&mut fields, spec, "format", "Output format", "formats");
            if qicut_spec_strings(spec, "formats").is_some_and(|formats| {
                formats
                    .iter()
                    .any(|format| format.eq_ignore_ascii_case("gif"))
            }) {
                fields.push(json!({
                    "name": "frames",
                    "title": "GIF frame count",
                    "scope": "arguments",
                    "type": "integer",
                    "minimum": 2,
                    "maximum": 16,
                    "default": 8,
                    "required": false
                }));
                fields.push(json!({
                    "name": "frame-ms",
                    "title": "GIF frame duration (ms)",
                    "scope": "arguments",
                    "type": "integer",
                    "minimum": 20,
                    "maximum": 2000,
                    "default": 120,
                    "required": false
                }));
            }
            if spec.is_some_and(|values| {
                values.get("transparent").and_then(Value::as_bool) == Some(true)
            }) {
                fields.push(qicut_argument_field(
                    "transparent",
                    "Transparent background",
                    "boolean",
                    false,
                    "Use only when the selected model advertises transparent output.",
                ));
            }
            let max_references = qicut_reference_limit(spec, "refs", 32);
            if max_references > 0 {
                asset_inputs.push(qicut_asset_field(
                    "ref",
                    "Reference images",
                    "image",
                    max_references,
                    false,
                    "Selected assets become logical paths in arguments.ref and matching entries in inputs.",
                ));
            }
            for (flag, capability, title) in [
                ("mask", "mask", "Mask image"),
                ("markup", "markup", "Markup guide"),
            ] {
                if spec.is_some_and(|values| {
                    values.get(capability).and_then(Value::as_bool) == Some(true)
                }) {
                    asset_inputs.push(qicut_asset_field(
                        flag,
                        title,
                        "image",
                        1,
                        false,
                        "Select one registered image asset when this editing input is needed.",
                    ));
                }
            }
        }
        "video" => {
            add_prompt("prompt", "Video prompt");
            let needs = spec
                .and_then(|values| values.get("needs"))
                .and_then(Value::as_str);
            if needs.is_none()
                && let Some(field) =
                    qicut_duration_field("duration", "Duration (seconds)", spec, (4.0, 30.0))
            {
                fields.push(field);
            }
            fields.push(qicut_choice_field(
                "aspect-ratio",
                "Aspect ratio",
                spec,
                "ratios",
                QICUT_OPENFILM_VIDEO_RATIOS,
            ));
            qicut_optional_choices(&mut fields, spec, "resolution", "Resolution", "sizes");

            if needs == Some("clip") {
                asset_inputs.push(qicut_asset_field(
                    "video",
                    "Source video",
                    "video",
                    1,
                    true,
                    "This model requires a registered source video.",
                ));
            } else if needs == Some("audio") {
                asset_inputs.push(qicut_asset_field(
                    "audio",
                    "Source audio",
                    "audio",
                    1,
                    true,
                    "This model requires a registered source recording.",
                ));
                asset_inputs.push(qicut_asset_field(
                    "first-frame",
                    "First frame image",
                    "image",
                    1,
                    spec.is_some_and(|values| {
                        values.get("voiceNeedsVisual").and_then(Value::as_bool) == Some(true)
                    }),
                    "Optional visual source when supported by this model.",
                ));
            } else {
                let frames = spec.and_then(|values| values.get("frames"));
                let frames_required = frames.and_then(Value::as_str) == Some("first-required");
                let frames_allowed = frames_required
                    || frames.is_none()
                    || frames.and_then(Value::as_bool) != Some(false);
                if frames_allowed {
                    asset_inputs.push(qicut_asset_field(
                        "first-frame",
                        "First frame image",
                        "image",
                        1,
                        frames_required,
                        "Use this when generating from a starting image.",
                    ));
                    if frames.and_then(Value::as_str) != Some("first")
                        && frames.and_then(Value::as_str) != Some("first-required")
                    {
                        asset_inputs.push(qicut_asset_field(
                            "last-frame",
                            "Last frame image",
                            "image",
                            1,
                            false,
                            "Optional ending image paired with the first frame.",
                        ));
                    }
                }
                let max_references = qicut_reference_limit(spec, "refs", 32);
                if max_references > 0 {
                    asset_inputs.push(qicut_asset_field(
                        "input-reference",
                        "Reference images",
                        "image",
                        max_references,
                        false,
                        "Select up to the model's advertised image-reference limit.",
                    ));
                }
                if let Some(maximum) = qicut_spec_count(spec, "clip")
                    && maximum > 0
                {
                    asset_inputs.push(qicut_asset_field(
                        "video",
                        "Reference videos",
                        "video",
                        maximum,
                        false,
                        "Optional source clips for video-to-video or multimodal generation.",
                    ));
                }
                if let Some(maximum) = qicut_spec_count(spec, "voice")
                    && maximum > 0
                {
                    asset_inputs.push(qicut_asset_field(
                        "voice",
                        "Voice recordings",
                        "audio",
                        maximum,
                        false,
                        "Optional speech references when the model supports generated dialogue.",
                    ));
                }
            }
        }
        _ => {}
    }

    json!({
        "verb": verb,
        "model": {"id": model.id, "name": model.name},
        "dialogue": model.dialogue,
        "voice_cloning": model.clones,
        "fields": fields,
        "asset_inputs": asset_inputs,
        "submit": {
            "tool": "media.openfilm_run",
            "fixed_arguments": {"verb": verb, "model": model.id},
            "argument_fields_source": "merge fields with scope=arguments into arguments",
            "asset_mapping": "For each selected project asset, create inputs[{path,asset_id}] using the identical path placed in its argument flag.",
            "cost_approval": "A new provider run requires explicit user approval before setting cost_approved_by_user=true."
        }
    })
}

fn qicut_argument_field(
    name: &str,
    title: &str,
    field_type: &str,
    required: bool,
    description: &str,
) -> Value {
    json!({
        "name": name,
        "title": title,
        "scope": "arguments",
        "type": field_type,
        "required": required,
        "description": description
    })
}

fn qicut_asset_field(
    flag: &str,
    title: &str,
    media_kind: &str,
    max_items: usize,
    required: bool,
    description: &str,
) -> Value {
    json!({
        "argument": flag,
        "title": title,
        "type": "registered_asset",
        "media_kind": media_kind,
        "max_items": max_items,
        "required": required,
        "description": description,
        "mapping": "Place each asset's safe logical path in arguments[argument] and the matching {path,asset_id} in inputs."
    })
}

fn qicut_choice_field(
    name: &str,
    title: &str,
    spec: Option<&serde_json::Map<String, Value>>,
    spec_key: &str,
    fallback: &[&str],
) -> Value {
    let choices = qicut_spec_strings(spec, spec_key)
        .unwrap_or_else(|| fallback.iter().map(|value| (*value).to_owned()).collect());
    json!({
        "name": name,
        "title": title,
        "scope": "arguments",
        "type": "string",
        "enum": choices,
        "required": false
    })
}

fn qicut_optional_choices(
    fields: &mut Vec<Value>,
    spec: Option<&serde_json::Map<String, Value>>,
    name: &str,
    title: &str,
    spec_key: &str,
) {
    if qicut_spec_strings(spec, spec_key).is_some() {
        let field = qicut_choice_field(name, title, spec, spec_key, &[]);
        fields.push(field);
    }
}

fn qicut_spec_strings(
    spec: Option<&serde_json::Map<String, Value>>,
    key: &str,
) -> Option<Vec<String>> {
    let values = spec?.get(key)?.as_array()?;
    let choices = values
        .iter()
        .filter_map(Value::as_str)
        .filter(|value| !value.is_empty() && value.len() <= 64)
        .map(str::to_owned)
        .collect::<Vec<_>>();
    (!choices.is_empty()).then_some(choices)
}

fn qicut_duration_field(
    name: &str,
    title: &str,
    spec: Option<&serde_json::Map<String, Value>>,
    fallback: (f64, f64),
) -> Option<Value> {
    let fixed = spec
        .and_then(|values| values.get("only"))
        .and_then(Value::as_array)
        .filter(|values| !values.is_empty())
        .map(|values| {
            values
                .iter()
                .filter_map(Value::as_f64)
                .filter(|value| value.is_finite() && *value > 0.0 && *value <= 1800.0)
                .collect::<Vec<_>>()
        })
        .filter(|values| !values.is_empty());
    if let Some(values) = fixed {
        return Some(json!({
            "name": name,
            "title": title,
            "scope": "arguments",
            "type": "number",
            "enum": values,
            "required": false
        }));
    }
    let range = spec
        .and_then(|values| values.get("seconds"))
        .and_then(Value::as_array)
        .filter(|values| values.len() == 2)
        .and_then(|values| Some((values[0].as_f64()?, values[1].as_f64()?)))
        .filter(|(minimum, maximum)| {
            minimum.is_finite()
                && maximum.is_finite()
                && *minimum > 0.0
                && *maximum >= *minimum
                && *maximum <= 1800.0
        })
        .unwrap_or(fallback);
    if !range.0.is_finite()
        || !range.1.is_finite()
        || range.0 <= 0.0
        || range.1 < range.0
        || range.1 > 1800.0
    {
        return None;
    }
    Some(json!({
        "name": name,
        "title": title,
        "scope": "arguments",
        "type": "number",
        "minimum": range.0,
        "maximum": range.1,
        "required": false
    }))
}

fn qicut_reference_limit(
    spec: Option<&serde_json::Map<String, Value>>,
    key: &str,
    default: usize,
) -> usize {
    match spec.and_then(|values| values.get(key)) {
        None => default,
        Some(_) => qicut_spec_count(spec, key).unwrap_or(0),
    }
}

fn qicut_spec_count(spec: Option<&serde_json::Map<String, Value>>, key: &str) -> Option<usize> {
    let count = spec?.get(key)?;
    let value = count
        .as_u64()
        .or_else(|| count.as_bool().filter(|enabled| *enabled).map(|_| 1))?;
    usize::try_from(value).ok().filter(|value| *value <= 32)
}
